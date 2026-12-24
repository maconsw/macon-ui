//! Hợp đồng Invalidation của retained UI (experimental; ADR 0017 QĐ-1, QĐ-2, QĐ-3 phần quy tắc, QĐ-6).
//!
//! Module này là **hợp đồng và hàm thuần**: kiểu [`Invalidation`], hàm phân loại thay đổi của một node
//! thành bit, và các điều khoản mà mọi WP sau phải giữ.
//!
//! **Nơi sinh bit (U-R2).** Mỗi khung (`RedrawRequested`) của `UiApp` mở một **khung bit** mới: mọi bit của khung
//! trước bị bỏ. Bit của một node trong khung là hợp của:
//! - lúc dựng lại, bước áp `reconcile` so phần tử cũ và mới của mỗi node **giữ đời** bằng hàm phân loại nông (node mới
//!   hay bị đặt lại nhận `STRUCTURE | LAYOUT | PAINT`; node bị gỡ được ghi lại theo `NodeId` của đời vừa kết thúc);
//! - ngay trước khi vẽ, so với mốc "đã vẽ" (chỉ chốt **sau** khi lần vẽ của khung thành công **và** layout của khung
//!   hiện hành): `WidgetState` (`classify_state`); môi trường cho **mọi** node: theme của cây đã dựng, viewport,
//!   `scale_factor` và thế hệ chữ của **layout đã áp** (`classify_env`), và tỉ lệ hay thế hệ chữ chỉ painter đọc (lần dựng
//!   bị từ chối nên layout giữ đầu vào cũ: `PAINT` không `LAYOUT`); focus của cửa sổ đổi cho node đang focus (vòng focus)
//!   **và mọi canvas** (painter nhận `window_focused`), đều `PAINT`; khung mà lần vẽ này dùng của ô nhập (`TextInput`: độ
//!   lệch cuộn ngang, pha nhấp nháy của con trỏ) và của ô nhiều dòng (`TextArea`: độ lệch cuộn ngang **và dọc**, pha nhấp
//!   nháy), khác khung đã vẽ hay chỉ có ở một bên: `PAINT` cho ô đó. Không có mốc thì mọi node nhận
//!   `STRUCTURE | LAYOUT | PAINT`: khung đầu, sau một lần vẽ lỗi, và sau một khung vẽ trên **layout cũ** (lần dựng khung
//!   lỗi: viewport hay `view` bị từ chối, `relayout` lỗi). Khung vẽ trên layout cũ không chốt mốc nào, nên mọi khung sau
//!   nó tới khung đầu tiên vừa áp được layout vừa vẽ thành công đều nhận bit đầy đủ (`UiApp::redraw`, cờ `layout_stale`).
//!
//! Bit được lưu trong nút arena (`NodeId`) và đếm ở `UiFrameStats::bit_counts`. **Chưa có pha nào dùng bit để bỏ
//! việc** (hành vi ngoài không đổi): mỗi `RedrawRequested` vẫn vẽ cả cây; layout cả cây chạy khi dựng lại `view` hoặc
//! khi có yêu cầu layout lại (cuộn), như trước. U-R3 mới có cờ bẩn và lan truyền.
//!
//! # Các bit ([`Invalidation`])
//!
//! Một bitset 4 bit: tập việc phải **tính lại** cho một node. Các bit kết hợp với nhau; bit **không** tự suy
//! ra bit khác, hệ quả giữa các node và giữa các pha do quy tắc lan truyền (mục dưới) quyết.
//!
//! | Bit | Nghĩa | Ai sinh |
//! |---|---|---|
//! | [`PAINT`](Invalidation::PAINT) | phát lại lệnh vẽ của **chính** node | thuộc tính vẽ, state hover/press, hình học đổi sau layout |
//! | [`COMPOSITE`](Invalidation::COMPOSITE) | chỉ biến đổi hoặc độ mờ của lớp | **chưa có nguồn sinh**; giữ chỗ cho E-C4 |
//! | [`LAYOUT`](Invalidation::LAYOUT) | đo lại và đặt lại node | thuộc tính layout, nội dung chữ, kiểu chữ |
//! | [`STRUCTURE`](Invalidation::STRUCTURE) | danh sách con đổi (thêm, bớt, đổi thứ tự) hoặc đổi loại | reconcile |
//!
//! # Phân loại thuộc tính → bit (QĐ-2)
//!
//! Hàm phân loại so **nông** (chỉ thuộc tính của chính node, không đệ quy vào con) và dùng `match` /
//! destructuring **đầy đủ**, không có nhánh `_` hay `..`. Trong crate `#[non_exhaustive]` không có tác dụng,
//! nên thêm biến thể `ElementKind` hay thêm trường vào `StyleProps`, `LayoutProps`, `InteractionProps`,
//! `WidgetState` mà chưa
//! phân loại thì **không biên dịch được**. Đó là cách ép hợp đồng mà không phải dựa vào review.
//!
//! | Thay đổi (cùng `WidgetId`) | Bit trên node |
//! |---|---|
//! | `tag` khác | `STRUCTURE` (node và cả cây con bị reset, quy tắc 5 ở [`runtime`](crate::runtime)) |
//! | `key` khác | không phân loại: là id khác (một node bị xoá, một node được thêm) |
//! | con thêm, bớt, hoặc đổi thứ tự | `STRUCTURE` trên **cha** |
//! | trường bất kỳ của [`LayoutProps`], hoặc `padding` có/không đặt tường minh | `LAYOUT` |
//! | `Label.text`, `Button.label` | `LAYOUT \| PAINT` |
//! | `Button.on_press`: `Some` ↔ `None` | `PAINT` |
//! | `Button.on_press`: giá trị `Msg` khác | không bit nào (chỉ mục input dựng lại mỗi lần cây được thay) |
//! | `Modal.placement` | `LAYOUT` |
//! | `Modal.scrim` | `PAINT` |
//! | `Modal.on_dismiss` (`Some` ↔ `None` hoặc giá trị `Msg` khác), `Modal.initial_focus` | không bit nào (xem ghi chú dưới) |
//! | `Popup.anchor`, `Popup.match_width` | `LAYOUT` |
//! | `Popup.on_dismiss`, `Popup.initial_focus` | không bit nào (như `Modal`) |
//! | `Canvas.paint_key`; `Canvas.focusable` (hiệu lực: đã tính mặc định theo `on_event`) | `PAINT` |
//! | `Canvas.painter`, `Canvas.on_event` (closure khác), `Canvas.cursor`, `Canvas.key_capture`, `Canvas.ime_cursor_area` | không bit nào (painter chạy lại theo K1–K8, không theo closure; bốn trường còn lại chỉ dùng ở dispatch) |
//! | `StyleProps.text`, `font_weight`, `font_style`, `wrap` | `LAYOUT \| PAINT` |
//! | `StyleProps.color`, `border`, `radius`, `tone`, `disabled`, `surface` | `PAINT` |
//! | `InteractionProps.focusable`, `key_capture`, `cursor` | không bit nào (xem ghi chú dưới) |
//! | `WidgetState.hovered`, `pressed` | `PAINT` |
//! | `WidgetState.focused` | `PAINT` (node; segment vòng focus theo quy tắc 4) |
//! | `WidgetState.hover_part` | `PAINT` (lớp hover và nút đóng của tab dưới con trỏ; layout không đọc) |
//! | `TabBar`: số tab, khoá hoặc thứ tự tab đổi; `min_width`, `max_width` | `LAYOUT \| PAINT` (hình học các tab trong node đổi; không phải `STRUCTURE`: tab không có `WidgetId` riêng) |
//! | `TabBar.selected`; `Tab.label`, `Tab.status` (cả huy hiệu), `Tab.on_close`: `Some` ↔ `None` | `PAINT` (bề rộng tab không phụ thuộc nhãn hay huy hiệu) |
//! | `Tab.on_select`, `Tab.on_close`: giá trị `Msg` khác | không bit nào (như `Button.on_press`) |
//! | `TextInput.value`, `TextInput.max_len` khi chữ **hiển thị** (`display_value`: loại ký tự điều khiển, cắt theo `max_len`) đổi; `TextInput.placeholder` | `PAINT` (bề rộng ô không theo chữ: layout không đọc chúng) |
//! | `TextInput.value`, `max_len` mà chữ hiển thị không đổi (`max_len` 2 → `None` với `value = "ab"`) | không bit nào (cả hai đường vẽ chỉ đọc chữ hiển thị) |
//! | `TextInput.masked` | như `value`: `PAINT` khi chữ hiển thị đổi (hai mật khẩu cùng số grapheme: không bit nào) |
//! | `TextInput.on_change` (closure khác), `on_submit`, `on_cancel` (`Some` ↔ `None` hay giá trị khác) | không bit nào (chỉ dispatch đọc) |
//! | `WidgetState.edit`, `WidgetState.text_scroll_x` | `PAINT` (chữ, con trỏ, vùng chọn, preedit, cuộn ngang trong ô; layout không đọc) |
//! | `TextArea.value` khi chữ **hiển thị** (`display_value`: quy tắc nhiều dòng) đổi; `placeholder`, `wrap` | `PAINT` |
//! | `TextArea.value`, `min_rows`, `max_rows` khi số dòng của ô (`rows_for` chữ hiển thị: số đoạn kẹp vào `[min, max]`) đổi | `LAYOUT` (thêm `PAINT` nếu chữ hiển thị cũng đổi) |
//! | `TextArea.on_change` (closure khác), `on_submit`, `max_bytes` (chỉ chặn thao tác của người dùng, không cắt `value`) | không bit nào (chỉ dispatch đọc) |
//! | `WidgetState.text_scroll_y`, `WidgetState.area_caret` | `PAINT` (cuộn dọc, cột mong muốn, phía chỗ ngắt mềm, lần đưa con trỏ vào tầm nhìn của `TextArea`; layout không đọc) |
//! | `ListEntry`: `Header.title`, `Header.collapsed`; `Item.primary`, `secondary`, `leading`, `trailing`, `selected`, `grouped`; đổi giữa tiêu đề và mục | `PAINT` (hàng cao cố định `controls.list_row_height` và layout không đọc chữ, nên không bao giờ `LAYOUT`) |
//! | `Element::tooltip` | không bit nào ở `classify`: chỉ vẽ khi đang hiện, và `UiApp::seal_invalidation` đánh dấu `PAINT` trên phần tử khi khung chú thích đã vẽ đổi |
//! | nút của `Select`: cờ "↓ kích hoạt" của `Element` | không bit nào (chỉ dispatch đọc) |
//! | `Element::on_context_menu` (và của `ListItem`, `TableRow`) | không bit nào (chỉ dispatch đọc) |
//! | `ListEntry`: `Item.on_select`, `Item.on_activate`, `Header.on_toggle` (giá trị `Msg` khác, kể cả `Some` ↔ `None`) | không bit nào (chỉ dùng khi định tuyến input; không đổi hình hay vùng bấm) |
//! | `ListEntry`: `Cells.cells`, `Cells.selected` (U-TABLE); đổi giữa `Cells` và loại hàng khác | `PAINT` |
//! | `ListEntry`: cột của các widget trong ô (`Cells.slots`) | `PAINT` (hàng cao cố định; con của hàng khoá theo cột nên con mới tự mang bit của nút mới) |
//! | `ListEntry`: `Cells.widgets` (rỗng khi hàng đã vào cây: widget là con của hàng), `Cells.on_select`, `Cells.on_activate` | không bit nào |
//! | `ListEntry`: `Menu.label`; đổi giữa `Menu`, `Separator` và loại hàng khác (U-POPUP) | `LAYOUT \| PAINT` (mục của menu có bề rộng tự nhiên, đường ngăn có chiều cao riêng) |
//! | `ListEntry`: `Menu.selected` | `PAINT` |
//! | `ListEntry`: `Menu.on_select`, `Menu.enabled` (đi qua `StyleProps.disabled` của hàng) | không bit nào |
//! | `list`: số hàng, khoá hoặc thứ tự hàng đổi (thu/mở nhóm, thêm/xoá mục) | `STRUCTURE` trên node `list` (hàng là node có `WidgetId` theo khoá, H6) |
//! | `VirtualList.total`, `VirtualList.row_height` | `LAYOUT \| PAINT` (cỡ của danh sách và chỗ của mọi hàng) |
//! | `VirtualList.key_of`, `row`, `index_of` (closure khác), `overscan`, `first_selected` | không bit nào (nội dung hàng đi qua các hàng được dựng, là con của danh sách và tự phân loại; chỉ số đang chọn đi qua `WidgetState.active_item`) |
//! | `virtual_list`: dải hàng có node đổi (cuộn, dữ liệu đổi) | `STRUCTURE` trên node `virtual_list`, `STRUCTURE \| LAYOUT \| PAINT` trên hàng mới (như mọi con thêm, bớt) |
//! | `WidgetState.active_item` | `PAINT` (vòng focus của hàng hoạt động; không đổi hình học, nên không `LAYOUT`) |
//! | `SplitPane`: trục, cỡ hay `min` của ô | `LAYOUT` (chính node không vẽ khác; các ô và vạch dời chỗ nhận `PAINT` theo quy tắc 3) |
//! | `SplitPane`: `on_resize` (closure khác), `live` | không bit nào (chỉ dispatch đọc) |
//! | `split_pane`: thêm hay bớt ô | `STRUCTURE` trên node `split_pane` (danh sách con đổi), kèm `LAYOUT` |
//! | `Dock`: cây (chia, tỉ lệ) hay cỡ nhỏ nhất của nhóm | `LAYOUT` (như `SplitPane`) |
//! | `Dock`: `on_action` (closure khác) | không bit nào (chỉ dispatch đọc) |
//! | `dock`: thêm, bớt nhóm hay chia, đổi bảng đang chọn | `STRUCTURE` trên node `dock` (danh sách con đổi) |
//! | `Splitter`: trục | `PAINT` (hướng của đường giữa vạch) |
//! | `Table` | không bit nào (không có dữ liệu); thêm, bớt cột là `STRUCTURE` trên `split_pane` của tiêu đề |
//! | `Checkbox.label` | `LAYOUT \| PAINT` |
//! | `Checkbox.state` | `PAINT` |
//! | `Checkbox.on_toggle`: giá trị `Msg` khác | không bit nào (chỉ dispatch đọc) |
//! | `Switch.label` | `LAYOUT \| PAINT` |
//! | `Switch.on` | `PAINT` |
//! | `Switch.on_toggle`: giá trị `Msg` khác | không bit nào (chỉ dispatch đọc) |
//! | `ProgressBar.value` (đã kẹp, không bao giờ `NaN`) | `PAINT` |
//! | `RadioGroup.selected` | `PAINT` (vòng focus); mục cũ và mục mới cũng `PAINT` |
//! | `RadioGroup`: thêm, bớt mục | `STRUCTURE` (danh sách con đổi) |
//! | `RadioGroup.on_select`: closure khác | không bit nào (chỉ dispatch đọc) |
//! | `Radio.label` | `LAYOUT \| PAINT` |
//! | `Radio.selected` | `PAINT` |
//! | `Slider`: giá trị (đã kẹp, không bao giờ `NaN`), `min`, `max` | `PAINT` |
//! | `Slider.step`, `Slider.on_change`: closure khác | không bit nào (chỉ dispatch đọc) |
//! | `Image.source`: cỡ pixel, `region`, `density` | `LAYOUT \| PAINT` |
//! | `Image`: tay cầm texture, `fit`, `sampling`, `opacity` | `PAINT` |
//! | Nội dung texture đổi mà tay cầm giữ nguyên | không bit nào (app tự xin khung sau `update_texture`) |
//! | `WidgetState.drop_preview` | `PAINT` (hình xem trước của lần kéo tab, vẽ trên node `dock` sau mọi hậu duệ của nó) |
//! | `WidgetState.split_sizes` | `LAYOUT` (cỡ tạm của các ô khi đang kéo). Trên vạch của `dock` (tỉ lệ tạm): thêm `LAYOUT` trên node `dock` (quy tắc 1) |
//! | `WidgetState.scroll_offset` | `LAYOUT \| PAINT` (dời vị trí con **và** là đầu vào vẽ của chính node: dải tab của `TabBar` cuộn ngang theo nó, không đổi `rect` của node nên quy tắc 3 không bắt được) |
//! | theme | `LAYOUT \| PAINT` toàn cây |
//! | viewport | `LAYOUT` toàn cây |
//! | `scale_factor` | `LAYOUT \| PAINT` toàn cây (xem ghi chú dưới) |
//! | thế hệ chữ (font, generic) | `LAYOUT \| PAINT` toàn cây |
//!
//! Ghi chú:
//! - `StyleProps.surface` chỉ cho bit `PAINT` trên **chính node**. Màu chữ của con cháu phụ thuộc nền của tổ
//!   tiên (phụ thuộc vẽ khai báo, quy tắc 4 dưới đây) nên việc đánh dấu con cháu là việc của lan truyền (U-R3),
//!   không phải của hàm phân loại nông.
//! - `STRUCTURE` do thêm/bớt/đổi thứ tự con là bit **trên cha**; việc nó kéo theo `LAYOUT` trên cha và việc con
//!   mới mang `LAYOUT | PAINT` thuộc quy tắc 5 dưới đây.
//! - `scale_factor` là `LAYOUT | PAINT`: đổi scale đổi cả hình học pixel lẫn lệnh vẽ (phép snap theo
//!   pixel nằm ở pha vẽ, và bảng kích hoạt canvas K4 yêu cầu painter chạy lại), mà bit không tự suy ra bit. Nguyên
//!   tắc: bit sinh ra ⊇ bit tối thiểu; dư bit chỉ tốn hiệu năng, thiếu bit là lỗi đúng-sai. Bảng gốc của ADR 0017
//!   (QĐ-2) ghi `LAYOUT`; dòng đó sẽ được đổi thành `LAYOUT | PAINT` ở PR engine riêng.
//! - `InteractionProps` (U6) không cho bit nào: `layout` và `paint` không đọc trường nào của nó. `key_capture`
//!   chỉ dùng khi định tuyến phím; hình `cursor` đi thẳng tới `UiHost::set_cursor` khi đồng bộ con trỏ, không
//!   qua danh sách vẽ. Hệ quả nhìn thấy được của chúng đều đi qua state: `focusable` đổi làm focus bị bỏ hay
//!   chuyển lúc chốt khung (`WidgetState.focused`), `cursor` có/không làm node thành/thôi là đích hover
//!   (`WidgetState.hovered`); hai trường đó cho `PAINT` qua `classify_state`. Trùng hàng `InteractionProps.*` →
//!   `NONE` của ADR 0017 QĐ-2. Nếu sau này vẽ đọc một trường của nó (ví dụ vẽ khác khi focus được), nhánh này
//!   phải đổi.
//! - `WidgetState.focused` (U6) cho `PAINT`, không `LAYOUT`: layout không đọc focus; vẽ đọc nó để phát vòng
//!   focus (vẽ sau cùng, ngoài thứ tự cây). Vòng focus là segment riêng của node (H4), nên `PAINT` trên node cũ và
//!   node mới cùng quy tắc 4 là đủ. Focus của **cửa sổ** (`window_focused`) cũng đổi vòng focus nhưng không thuộc
//!   `WidgetState`; nó là phụ thuộc vẽ của node đang focus và của mọi canvas (U-R2: `UiRuntime::seal_frame_bits` đánh
//!   dấu cả hai khi nó đổi, xem ghi chú Canvas dưới; U-R3 giữ phụ thuộc này khi chuyển sang setter).
//! - `Modal` (U-OVERLAY): `placement` đổi chỗ đặt nội dung nên `LAYOUT`; `scrim` đổi lệnh vẽ nền mờ nên `PAINT`. `on_dismiss`
//!   chỉ dùng khi nhấp scrim hoặc Esc (chỉ mục input dựng lại mỗi khung) và `initial_focus` chỉ đọc lúc modal mở, nên cả hai
//!   không bit nào. Hệ quả nhìn thấy được của việc mở/đóng modal (focus chuyển vào, trả về; hover bị chặn) đi qua
//!   `WidgetState.focused` và `WidgetState.hovered`, đã là `PAINT`. Ngăn xếp khôi phục focus nằm ở `UiRuntime`, không phải
//!   `WidgetState`, nên không có hàng riêng. Phụ thuộc vẽ khai báo mới (quy tắc 4): scrim phủ cả vùng của `modal`, nên
//!   khi vùng đó đổi thì chính node `modal` nhận `PAINT` theo quy tắc 3; khung của nội dung được vẽ bởi node `modal` từ
//!   `rect` của con đầu, nên `rect` của con đầu đổi cũng làm node `modal` phải vẽ lại (U-R3 phải ghi phụ thuộc này).
//! - `Popup` (U-POPUP): như `Modal`, kể cả phụ thuộc vẽ khung theo `rect` của con đầu. Phụ thuộc **layout** mới: chỗ đặt nội dung
//!   đọc `rect` đã cuộn của neo, một node ở nhánh khác. Layout chạy lại cả cây nên chưa cần đánh dấu; layout một phần phải ghi
//!   phụ thuộc này.
//! - Canvas (U-CANVAS) đã có hàng ở bảng trên. `focused`, `hovered` và `pressed` của canvas là hàng K7 của bảng kích
//!   hoạt; `window_focused` là đầu vào của painter nên cũng phải làm painter chạy lại. Ở U-R2 cả bốn cho `PAINT` trên
//!   canvas khi chốt bit (`UiRuntime::seal_frame_bits`: ba trường đầu qua `classify_state`, `window_focused` đánh dấu
//!   **mọi** canvas); khi U-R3 cài setter state, cả bốn vẫn phải đánh dấu `PAINT` cho canvas. Modal mở/đóng đổi
//!   `focused`/`hovered` của canvas nền (bỏ focus khi mở, trả focus khi đóng) qua chính các setter đó, nên không cần
//!   hàng riêng cho cặp canvas × modal.
//! - Cuộn có giới hạn và thanh cuộn (U7) không thêm trường nào vào `Element`, `StyleProps`, `LayoutProps`,
//!   `InteractionProps` hay `WidgetState` (chỉ dùng `scroll_offset`, `pressed` và `StyleProps::disabled`), nên không
//!   thêm hàng vào bảng. Giới hạn `[0, max_offset]` là kết quả của layout (`LayoutNode::scroll`), không phải thuộc
//!   tính: `layout` kẹp độ lệch, `UiApp` ghi giá trị đã kẹp về runtime, và ép bằng `setter` duy nhất
//!   `UiRuntime::set_scroll_offset` (H5). Thanh cuộn là lớp vẽ ngoài thứ tự cây (H4), vẽ **sau** mọi hậu duệ của
//!   `ScrollView`; đầu vào vẽ của nó là `LayoutNode::scroll` (độ lệch, thanh), `rect`, `clip` và `content_size` của
//!   `ScrollView` cùng `WidgetState::pressed`/`StyleProps::disabled`. Quy tắc 3 (layout ⇒ paint) vì vậy xét cả
//!   `content_size` và `scroll` của `LayoutNode` (đã ghi ở quy tắc 3 dưới đây): nội dung dài ra hay ngắn đi đổi con
//!   trượt mà không đổi `rect` của `ScrollView`. Độ lệch đổi làm mọi hậu duệ dời chỗ (`LAYOUT | PAINT` trên node cuộn,
//!   `PAINT` trên hậu duệ theo quy tắc 3). Canvas trong `ScrollView` dời chỗ theo độ lệch nhận `PAINT` theo quy
//!   tắc 3, và painter của nó chạy lại vì `rect` tuyệt đối đổi (hàng K3 của bảng kích hoạt canvas).
//!
//! Số thực so bằng `PartialEq` của `f32`: `NaN` không bằng chính nó nên luôn cho bit (dư bit, không bao giờ
//! thiếu bit).
//!
//! # Quy tắc lan truyền (QĐ-3; hợp đồng cho U-R3, U-L1..L3)
//!
//! 1. **Lên (cắt sớm):** node có `LAYOUT` được đo lại. Nếu kích thước tự nhiên và kích thước cuối dưới **cùng**
//!    ràng buộc không đổi, cha **không** bị đánh dấu; ngược lại cha nhận `LAYOUT`. Cha `Fixed` hấp thụ.
//!    **Phụ thuộc layout khai báo** (không bị cắt sớm): `split_sizes` của vạch trong `dock` ⇒ `LAYOUT` trên node `dock`
//!    (cỡ tự nhiên của vạch không đổi nhưng chỗ các ô đổi, và `dock` tính chỗ đó); `UiRuntime::seal_frame_bits` đặt bit.
//! 2. **Xuống (theo ràng buộc):** cha layout lại thì giao ràng buộc mới cho con; con có cùng ràng buộc và thuộc
//!    tính thì giữ kết quả. Nếu chỉ vị trí dời, cả cây con được dời toạ độ (không đo lại) và nhận `PAINT`.
//! 3. **Layout ⇒ Paint:** sau layout, node có `rect`, `content`, `wrap_width`, `clip`, `content_size`, `scroll` hoặc `columns`
//!    khác khung trước nhận `PAINT`. `wrap_width` là bề rộng xuống dòng **chưa snap** của nhãn `wrap`: nó đổi được (kéo vạch
//!    chưa tới một pixel) khi mọi hộp đã snap giữ nguyên. `columns` là mép các cột của một hàng trong bảng (U-TABLE): kéo vạch tiêu đề đổi nó mà `rect` của
//!    hàng giữ nguyên. `content_size` và `scroll` bắt thay đổi của thanh cuộn khi `rect` giữ nguyên: nội dung dài ra hay ngắn đi, độ
//!    lệch đã áp hay con trượt (`ScrollInfo::thumb`) đổi thì `ScrollView` phải vẽ lại dù hộp của nó không đổi.
//! 4. **Phụ thuộc vẽ khai báo** (danh sách đóng; thêm phụ thuộc phải sửa ADR hoặc module này): `surface` của tổ
//!    tiên → màu chữ của con cháu tới node có `surface` riêng; focus → node cũ, node mới và segment vòng focus;
//!    `clip` của tổ tiên → con cháu; thế hệ chữ, theme, scale → toàn cây; `rect` của con đầu của `modal` → chính node
//!    `modal` (nó vẽ khung của nội dung, U-OVERLAY); `rect` của hàng mà `WidgetState::active_item` của một `list` trỏ tới →
//!    chính node `list` (vòng focus của danh sách là segment riêng của node `list` vẽ **bên trong** hàng hoạt động, U-LIST; đổi
//!    hàng hoạt động, hay hàng đó dời chỗ vì cuộn hoặc vì hàng phía trên thêm/bớt, thì segment đó phải vẽ lại). Với
//!    `virtual_list`, hàng đó có thể không có node: hộp của nó tính từ chỉ số (`UiRuntime::virtual_state`) và `content` của
//!    danh sách.
//! 5. **`STRUCTURE`** trên cha ⇒ `LAYOUT` trên cha. Node bị xoá để lại vùng hỏng là rect cũ. Node bị reset (đổi
//!    loại) coi như xoá rồi thêm, và node mới mang `LAYOUT | PAINT`.
//! 6. **`COMPOSITE`** không lan sang layout hay paint.
//! 7. **Bất biến:** sau lan truyền, kết quả incremental **bằng** kết quả tính toàn bộ (`LayoutTree ==`,
//!    `DisplayList ==`). Thiếu một phụ thuộc là lỗi đúng-sai, không phải lỗi hiệu năng.
//!
//! # Điều khoản H1–H8 (QĐ-6; ràng buộc U6, U7, U-CANVAS, U-LIST, U-TABS, U-OVERLAY, U8b)
//!
//! - **H1.** Module này có `Invalidation` và hàm phân loại với `match`/destructuring đầy đủ. WP thêm biến thể
//!   hay trường mới thì sửa hàm phân loại và thêm hàng test trong cùng PR.
//! - **H2.** Canvas **không** được hứa "painter được gọi mỗi khung". Painter chạy lại **đúng và chỉ** theo bảng
//!   kích hoạt K1–K8 của ADR 0017 QĐ-6.1; cách **duy nhất** để app ép chạy lại là đổi `paint_key`. Rustdoc của
//!   `Canvas` (U-CANVAS) phải nói rõ từ bản đầu: app đọc thời gian trong painter sẽ sai.
//! - **H3.** Paint **phân rã theo node**: lệnh vẽ của một node chỉ phụ thuộc thuộc tính của nó, `LayoutNode`
//!   của nó, `WidgetState` của nó, đầu vào vẽ và các phụ thuộc khai ở quy tắc 4. Không đọc state của anh em.
//! - **H4.** Lớp vẽ ngoài thứ tự cây (vòng focus, thanh cuộn, scrim, popup) phát thành **segment riêng có vai
//!   trò**, để vùng hỏng của chúng không kéo cả cây.
//! - **H5.** State widget chỉ được đổi qua setter `pub(crate)` trả `bool` "có đổi", và setter đánh dấu bit
//!   (mẫu có sẵn ở U6: `set_focus`, `set_hover`). Trường mới của `WidgetState` phải có hàng trong bảng và nhánh
//!   trong `classify_state`; `state_mut` công khai đổi state mà runtime không biết là lỗ hổng cần đóng (U-R3).
//! - **H6.** Mục danh sách, tab, hàng terminal có `key`. Con không khoá định danh theo vị trí (quy tắc 3 ở
//!   [`runtime`](crate::runtime)): chèn ở đầu làm trượt id và cache của các anh em sau. Kết quả vẫn đúng, chỉ
//!   trượt cache.
//! - **H7.** Phương thức mới của `UiHost` (trait công khai) **phải có cài đặt mặc định**; thêm phương thức bắt
//!   buộc là phá API.
//! - **H8.** `view` và painter là hàm thuần: không I/O, không đọc đồng hồ, không đọc trạng thái chia sẻ ngoài giá
//!   trị đã bắt khi dựng `view`. Nhờ vậy incremental so được với đường toàn bộ.
//!
//! # Chi phí
//!
//! Phân loại một cặp node không cấp phát (chỉ so sánh, không có `Vec`/`String`/`Box`), **trừ `TextInput`** (dưới):
//! O(số con) cho so khoá con cộng O(độ dài chữ) khi nhãn có chữ; mọi thuộc tính còn lại là O(1) mỗi trường.
//! **Ngoại lệ `TextInput`:** chữ được so là chữ **hiển thị** của mỗi bên (`TextInput::display_value`, quy tắc duy nhất
//! `text_edit::normalized`), O(độ dài `value`) mỗi bên (quét ký tự điều khiển, đếm grapheme khi có `max_len`). Nó mượn
//! `value` khi không có gì để loại (cắt theo `max_len` cũng chỉ mượn một lát), và **cấp phát một `String`** cho bên nào
//! có ký tự điều khiển (`"a\nb"`), vì phải so chữ đã loại chúng. Không chuẩn hoá sẵn lúc dựng `TextInput`: `value()`
//! công khai trả đúng chuỗi app đưa vào, và chuẩn hoá ở `view` sẽ tốn mỗi lần dựng thay vì chỉ khi so.
//! **Ngoại lệ `TabBar`:** một node chứa cả danh sách tab (tab không phải node), nên một cặp `TabBar` tốn O(T + Bₜ) với T là số tab của cặp
//! (lấy `min` của hai bên, cộng một phép so độ dài) và Bₜ là tổng số byte được so của các tab ghép cặp: khoá, nhãn,
//! chữ ngắn và `label` của huy hiệu (so `==` dừng ở byte khác đầu tiên, nên Bₜ là chặn trên); một thanh 100.000
//! tab là 100.000 lần so tab dù thanh chỉ là một node. Cả cây là O(N + T + B) với N là số node, T là tổng số tab
//! của mọi `TabBar` và B là tổng số byte chữ được so (`Label.text`, `Button.label`, `value` của `TextInput`, cùng Bₜ); chỉ khi độ dài chữ
//! mỗi node và số tab mỗi thanh bị chặn thì mới là O(N) theo số node. Số đo thật ở
//! `docs/research/ui-invalidation.md` (chưa có kịch bản `TabBar`).
//!
//! Cặp **không đổi** của nhãn, nút và vùng chứa đi lối tắt (`unchanged_common`): cùng các phép so, cùng bậc chi phí, nhưng
//! không dựng dữ kiện loại cho từng bên. Cặp có thay đổi trả thêm phần lối tắt đã so trước khi thấy khác.

use crate::components::kinds::canvas::Canvas;
use crate::components::kinds::checkbox::{CheckState, Checkbox};
use crate::components::kinds::dock::{DockCell, DockParts};
use crate::components::kinds::image::{Image, ImageFit, ImageSource};
use crate::components::kinds::list::{ListEntry, ListHeader, ListItem};
use crate::components::kinds::menu::MenuItem;
use crate::components::kinds::modal::Placement;
use crate::components::kinds::popup::Anchor;
use crate::components::kinds::progress::ProgressBar;
use crate::components::kinds::radio::{Radio, RadioSpec};
use crate::components::kinds::slider::Slider;
use crate::components::kinds::split::{PaneFact, SplitAxis, SplitSpec};
use crate::components::kinds::switch::Switch;
use crate::components::kinds::table::TableRow;
use crate::components::kinds::tabs::{Tab, TabBar};
use crate::components::kinds::text_area::TextArea;
use crate::components::kinds::text_input::TextInput;
use crate::components::kinds::virtual_list::{RowHeight, VirtualList};
use crate::components::{Element, ElementKind, InteractionProps, StyleProps};
use crate::engine::display_list::ImageSampling;
use crate::engine::geometry::Size;
use crate::engine::graphics::texture::{PixelRegion, TextureHandle};
use crate::layout_types::LayoutProps;
use crate::widget_state::WidgetState;
use core::fmt;
use core::ops::{BitOr, BitOrAssign};

/// Experimental: Tập việc phải tính lại cho một node. Các bit kết hợp với nhau (`|`, [`union`](Self::union)) và
/// **không** tự suy ra bit khác; hệ quả do quy tắc lan truyền quyết (xem tài liệu module).
///
/// Là kiểu `Copy` 1 byte. Nơi **sinh** bit là nội bộ crate; kiểu công khai để thống kê và test của app đọc.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Invalidation(u8);

impl Invalidation {
    /// Experimental: Không việc gì phải làm.
    pub const NONE: Self = Self(0);
    /// Experimental: Phát lại lệnh vẽ của chính node.
    pub const PAINT: Self = Self(1 << 0);
    /// Experimental: Chỉ biến đổi hoặc độ mờ của lớp; không layout, không paint lại nội dung. **Chưa có nguồn
    /// sinh**: bit giữ chỗ cho E-C4, thêm nguồn sau không phá API.
    pub const COMPOSITE: Self = Self(1 << 1);
    /// Experimental: Đo lại và đặt lại node.
    pub const LAYOUT: Self = Self(1 << 2);
    /// Experimental: Danh sách con đổi (thêm, bớt, đổi thứ tự) hoặc node đổi loại.
    pub const STRUCTURE: Self = Self(1 << 3);

    /// Experimental: Hợp của hai tập.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Experimental: `self` chứa mọi bit của `other` (`contains(NONE)` luôn đúng).
    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Experimental: `self` và `other` có ít nhất một bit chung.
    #[must_use]
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    /// Experimental: Không có bit nào.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl BitOr for Invalidation {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        self.union(rhs)
    }
}

impl BitOrAssign for Invalidation {
    fn bitor_assign(&mut self, rhs: Self) {
        *self = self.union(rhs);
    }
}

impl fmt::Debug for Invalidation {
    // In tên bit (`NONE`, `PAINT | LAYOUT`) thay cho số thô để thông báo lỗi test đọc được.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("NONE");
        }
        let names = [
            (Self::PAINT, "PAINT"),
            (Self::COMPOSITE, "COMPOSITE"),
            (Self::LAYOUT, "LAYOUT"),
            (Self::STRUCTURE, "STRUCTURE"),
        ];
        let mut first = true;
        for (bit, name) in names {
            if self.contains(bit) {
                if !first {
                    f.write_str(" | ")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        Ok(())
    }
}

/// `LAYOUT | PAINT`: nhãn đổi chữ hoặc kiểu chữ.
const LAYOUT_PAINT: Invalidation = Invalidation::LAYOUT.union(Invalidation::PAINT);

/// Bit của một node **mới** hoặc bị **đặt lại** (đời mới): `STRUCTURE | LAYOUT | PAINT` (quy tắc 5: coi như thêm, và
/// node mới mang `LAYOUT | PAINT`). Cũng là bit siêu tập an toàn khi không có phần tử cũ để so.
pub(crate) const FRESH: Invalidation = Invalidation::STRUCTURE.union(LAYOUT_PAINT);

/// Experimental: Số node của một khung mang từng bit (một node có nhiều bit được đếm ở mỗi bit của nó). Đọc qua
/// `UiFrameStats::bit_counts`. Là số đếm tất định (không phải thời gian).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct InvalidationCounts {
    /// Số node mang [`Invalidation::PAINT`].
    pub paint: u64,
    /// Số node mang [`Invalidation::COMPOSITE`] (luôn 0: bit chưa có nguồn sinh).
    pub composite: u64,
    /// Số node mang [`Invalidation::LAYOUT`].
    pub layout: u64,
    /// Số node mang [`Invalidation::STRUCTURE`].
    pub structure: u64,
}

impl InvalidationCounts {
    /// Cộng bit của một node.
    pub(crate) fn add(&mut self, bits: Invalidation) {
        let Self {
            paint,
            composite,
            layout,
            structure,
        } = self;
        for (bit, count) in [
            (Invalidation::PAINT, paint),
            (Invalidation::COMPOSITE, composite),
            (Invalidation::LAYOUT, layout),
            (Invalidation::STRUCTURE, structure),
        ] {
            *count += u64::from(bits.contains(bit));
        }
    }
}

/// Thay đổi ở cấp cửa sổ hoặc môi trường, không thuộc về một node (hàng "toàn cây" của bảng QĐ-2).
///
/// `match` trên enum này không có `_` nên thêm một nguồn thay đổi toàn cục mà chưa phân loại không biên dịch
/// được. Phạm vi là **toàn cây**: mọi node phải nhận bit này.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EnvChange {
    /// `Ui::theme` trả theme khác.
    Theme,
    /// Viewport (kích thước cửa sổ, dp) đổi: ràng buộc gốc đổi.
    Viewport,
    /// `scale_factor` đổi: phép snap pixel đổi.
    ScaleFactor,
    /// Thế hệ chữ của engine đổi (font hoặc generic).
    TextGeneration,
}

/// Bit cho một thay đổi toàn cục (xem [`EnvChange`]).
pub(crate) const fn classify_env(change: EnvChange) -> Invalidation {
    match change {
        EnvChange::Theme | EnvChange::TextGeneration => LAYOUT_PAINT,
        EnvChange::Viewport => Invalidation::LAYOUT,
        // Siêu tập an toàn (`LAYOUT | PAINT`): xem ghi chú ở tài liệu module.
        EnvChange::ScaleFactor => LAYOUT_PAINT,
    }
}

/// Dữ kiện của riêng một `ElementKind` mà phân loại cần so. Mỗi biến thể được liệt kê tường minh, từng trường
/// được destructure đủ (không `..`), nên thêm biến thể hay trường mới buộc phải quyết nó vào ô nào ở đây.
struct KindFacts<'a, Msg> {
    /// Chữ hiển thị (đổi ⇒ `LAYOUT | PAINT`).
    text: Option<&'a str>,
    /// Nút có hành vi không (`on_press` là `Some`); đổi ⇒ `PAINT`. Không so giá trị `Msg`.
    pressable: Option<bool>,
    /// Vị trí nội dung của lớp phủ; đổi ⇒ `LAYOUT`.
    placement: Option<Placement>,
    /// Lớp phủ có nền mờ không; đổi ⇒ `PAINT`.
    scrim: Option<bool>,
    /// Khoá vẽ lại của canvas (`Canvas::paint_key`); đổi ⇒ `PAINT` (hàng K2 của ADR 0017 QĐ-6.1).
    paint_key: Option<u64>,
    /// Canvas có nhận focus không (hiệu lực, đã tính mặc định theo `on_event`); đổi ⇒ `PAINT` (vòng focus).
    focusable: Option<bool>,
    /// Dữ liệu tab của `TabBar`; so bằng [`classify_tab_bar`].
    tab_bar: Option<&'a TabBar<Msg>>,
    /// Chữ vẽ trong ô nhập văn bản: chữ **hiển thị** (`TextInput::display_value`: `value` đã qua `text_edit::single_line_text`
    /// và cắt theo `max_len`, đúng chữ mà cả hai đường vẽ dùng) và `placeholder` (đã một dòng từ lúc dựng); đổi ⇒ `PAINT`
    /// (layout không đọc). `Cow`: mượn `value` trừ khi nó có ký tự điều khiển hay ngắt dòng (khi đó là chuỗi đã loại
    /// chúng, cấp phát: mục "Chi phí").
    input_text: Option<(std::borrow::Cow<'a, str>, &'a str)>,
    /// Ô nhiều dòng: chữ **hiển thị** (`TextArea::display_value`), chữ gợi ý và cách ngắt dòng (đổi ⇒ `PAINT`), số dòng
    /// của ô (`TextArea::rows_for`; đổi ⇒ `LAYOUT`).
    area: Option<AreaFacts<'a>>,
    /// Dữ liệu của một hàng danh sách; so bằng [`classify_list_entry`].
    list_entry: Option<&'a ListEntry<Msg>>,
    /// Số hàng và chiều cao hàng của một danh sách ảo; đổi ⇒ `LAYOUT | PAINT` (cỡ của danh sách và chỗ của mọi hàng).
    virtual_list: Option<(usize, RowHeight)>,
    /// Trục và các ô của `split_pane`; đổi ⇒ `LAYOUT`.
    split: Option<(SplitAxis, &'a [PaneFact])>,
    /// Các ô và cỡ nhỏ nhất của `dock`; đổi ⇒ `LAYOUT`.
    dock: Option<(&'a [DockCell], Size)>,
    /// Trục của một vạch; đổi ⇒ `PAINT`.
    splitter: Option<SplitAxis>,
    /// Trạng thái của một widget biểu mẫu; đổi ⇒ `PAINT`.
    control: Option<ControlFact>,
    /// Ảnh: cỡ pixel, `region` và `density` (đổi ⇒ `LAYOUT | PAINT`); tay cầm texture, `fit`, `sampling`, `opacity` (đổi ⇒
    /// `PAINT`).
    image: Option<ImageFacts>,
    /// Neo và `match_width` của `popup`; đổi ⇒ `LAYOUT`.
    popup: Option<(&'a Anchor, bool)>,
}

fn kind_facts<Msg>(kind: &ElementKind<Msg>) -> KindFacts<'_, Msg> {
    match kind {
        ElementKind::Label { text } => KindFacts {
            text: Some(text),
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
        },
        ElementKind::Button { label, on_press } => KindFacts {
            text: Some(label),
            pressable: Some(on_press.is_some()),
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
        },
        ElementKind::TabBar(bar) => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: Some(bar),
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
        },
        ElementKind::ListEntry(entry) => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: Some(entry),
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
        },
        ElementKind::Panel
        | ElementKind::Row
        | ElementKind::Column
        | ElementKind::Stack
        | ElementKind::List
        | ElementKind::Table
        | ElementKind::ScrollView
        | ElementKind::ScrollRow => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
        },
        ElementKind::Modal {
            // Chỉ dùng khi nhấp scrim hoặc Esc (chỉ mục input dựng lại mỗi khung, không so giá trị `Msg`); layout và
            // vẽ không đọc.
            on_dismiss: _,
            placement,
            scrim,
            // Chỉ đọc lúc modal mở, để chọn widget nhận focus; layout và vẽ không đọc.
            initial_focus: _,
        } => KindFacts {
            text: None,
            pressable: None,
            placement: Some(*placement),
            scrim: Some(*scrim),
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: None,
        },
        ElementKind::Popup {
            anchor,
            // Như `Modal`: chỉ dispatch đọc.
            on_dismiss: _,
            initial_focus: _,
            match_width,
        } => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: None,
            control: None,
            area: None,
            image: None,
            popup: Some((anchor, *match_width)),
        },
        ElementKind::Canvas { canvas } => {
            // Destructure đủ: thêm trường vào `Canvas` thì phải quyết nó vào ô nào. `painter` và `on_event` là
            // `Callback` (so địa chỉ, mỗi `view` một closure mới) nên không bao giờ cho bit (QĐ-6.1: Callback mới
            // không kích hoạt painter); `key_capture`, `ime_area` và `cursor` chỉ dùng khi dispatch (định tuyến
            // phím, host), không đổi lệnh vẽ (như `InteractionProps`).
            let Canvas {
                painter: _,
                on_event: _,
                focusable: _,
                key_capture: _,
                ime_area: _,
                cursor: _,
                paint_key,
            } = canvas;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: Some(*paint_key),
                focusable: Some(canvas.is_focusable()),
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::TextInput(input) => {
            // Destructure đủ: thêm trường vào `TextInput` thì phải quyết nó vào ô nào. `on_change` là `Callback` (so địa
            // chỉ, mỗi `view` một closure mới) nên không cho bit; `on_submit`/`on_cancel` chỉ đổi phím ô giữ (dispatch).
            // `value` và `max_len` vào bit qua chữ **hiển thị** (`display_value`): đường `paint` công khai vẽ đúng chữ đó, nên
            // đổi giới hạn mà chữ hiển thị đổi (`abcd`: 2 → 3 cho `ab` → `abc`) là `PAINT`, không đổi chữ hiển thị thì
            // không bit nào. Ô cao cố định, rộng theo `Length`: không bao giờ `LAYOUT`.
            let TextInput {
                value: _,
                on_change: _,
                on_submit: _,
                on_cancel: _,
                placeholder,
                max_len: _,
                masked: _,
            } = input;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: Some((input.display_value(), placeholder)),
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::TextArea(area) => {
            // Destructure đủ: thêm trường vào `TextArea` thì phải quyết nó vào ô nào. `on_change` (closure), `on_submit` và
            // `max_bytes` chỉ dispatch đọc. `value` vào bit qua chữ hiển thị; `value`, `min_rows`, `max_rows` vào `LAYOUT`
            // qua số dòng của ô.
            let TextArea {
                value: _,
                on_change: _,
                on_submit: _,
                placeholder,
                wrap,
                min_rows: _,
                max_rows: _,
                max_bytes: _,
            } = area;
            let shown = area.display_value();
            let rows = area.rows_for(&shown);
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: Some(AreaFacts {
                    shown,
                    placeholder,
                    wrap: *wrap,
                    rows,
                }),
                image: None,
                popup: None,
            }
        }
        ElementKind::SplitPane(spec) => {
            // Destructure đủ: thêm trường vào `SplitSpec` thì phải quyết nó vào ô nào. `on_resize` và `live` chỉ dispatch đọc.
            let SplitSpec {
                axis,
                panes,
                on_resize: _,
                live: _,
            } = spec;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: Some((*axis, panes)),
                dock: None,
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::Splitter(axis) => KindFacts {
            text: None,
            pressable: None,
            placement: None,
            scrim: None,
            paint_key: None,
            focusable: None,
            tab_bar: None,
            input_text: None,
            list_entry: None,
            virtual_list: None,
            split: None,
            dock: None,
            splitter: Some(*axis),
            control: None,
            area: None,
            image: None,
            popup: None,
        },
        ElementKind::Checkbox(checkbox) => {
            // Destructure đủ: thêm trường vào `Checkbox` thì phải quyết nó vào ô nào. `on_toggle` chỉ dispatch đọc.
            let Checkbox {
                label,
                state,
                on_toggle: _,
            } = checkbox;
            KindFacts {
                text: Some(label),
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Check(*state)),
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::Switch(switch) => {
            // Destructure đủ, như `Checkbox`.
            let Switch {
                label,
                on,
                on_toggle: _,
            } = switch;
            KindFacts {
                text: Some(label),
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Switch(*on)),
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::ProgressBar(progress) => {
            let ProgressBar { value } = progress;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Progress(*value)),
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::RadioGroup(spec) => {
            // Số mục đổi là `STRUCTURE` (danh sách con). `on_select` chỉ dispatch đọc.
            let RadioSpec {
                count: _,
                selected,
                on_select: _,
            } = spec;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::RadioGroup(*selected)),
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::Radio(radio) => {
            let Radio { label, selected } = radio;
            KindFacts {
                text: Some(label),
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Radio(*selected)),
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::Slider(slider) => {
            // Vẽ đọc giá trị **đã kẹp** (nên không bao giờ `NaN`) và khoảng; `step` và `on_change` chỉ dispatch đọc.
            let Slider {
                value: _,
                min,
                max,
                step: _,
                on_change: _,
            } = slider;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: Some(ControlFact::Slider([slider.value(), *min, *max])),
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::Dock(parts) => {
            // Destructure đủ: thêm trường vào `DockParts` thì phải quyết nó vào ô nào. `on_action` chỉ dispatch đọc.
            let DockParts {
                cells,
                min_group,
                on_action: _,
            } = parts;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: Some((cells, *min_group)),
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::VirtualList(list) => {
            // Destructure đủ: thêm trường vào `VirtualList` thì phải quyết nó vào ô nào. Bốn closure và chỉ số chỉ ảnh hưởng qua
            // các hàng được dựng (con của danh sách, tự phân loại) và mục hoạt động (`WidgetState::active_item`).
            let VirtualList {
                total,
                row_height,
                key_of: _,
                row: _,
                overscan: _,
                first_selected: _,
                index_of: _,
            } = list;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: Some((*total, *row_height)),
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: None,
                image: None,
                popup: None,
            }
        }
        ElementKind::Image(image) => {
            // Destructure đủ: thêm trường vào `Image` hay `ImageSource` thì phải quyết nó vào ô nào.
            let Image {
                source,
                fit,
                sampling,
                opacity,
            } = image;
            let ImageSource {
                texture,
                width,
                height,
                region,
                density,
            } = source;
            KindFacts {
                text: None,
                pressable: None,
                placement: None,
                scrim: None,
                paint_key: None,
                focusable: None,
                tab_bar: None,
                input_text: None,
                list_entry: None,
                virtual_list: None,
                split: None,
                dock: None,
                splitter: None,
                control: None,
                area: None,
                popup: None,
                image: Some(ImageFacts {
                    texture: *texture,
                    size: (*width, *height),
                    region: *region,
                    density: *density,
                    fit: *fit,
                    sampling: *sampling,
                    opacity: *opacity,
                }),
            }
        }
    }
}

/// Phần của một ảnh mà layout và vẽ đọc.
struct ImageFacts {
    texture: Option<TextureHandle>,
    size: (u32, u32),
    region: Option<PixelRegion>,
    density: f32,
    fit: ImageFit,
    sampling: ImageSampling,
    opacity: f32,
}

/// Trạng thái hiện của một widget biểu mẫu ([`KindFacts::control`]): chỉ lượt vẽ đọc.
#[derive(Debug, Clone, Copy, PartialEq)]
enum ControlFact {
    Check(CheckState),
    Switch(bool),
    Progress(f32),
    /// Mục đang chọn của nhóm: vòng focus vẽ quanh nó.
    RadioGroup(Option<usize>),
    Radio(bool),
    /// Giá trị đã kẹp, `min`, `max`.
    Slider([f64; 3]),
}

/// Dữ kiện phân loại của một `TextArea` ([`KindFacts::area`]).
#[derive(PartialEq)]
struct AreaFacts<'a> {
    shown: std::borrow::Cow<'a, str>,
    placeholder: &'a str,
    wrap: crate::components::kinds::text_area::Wrap,
    rows: usize,
}

fn classify_kind<Msg>(old: &ElementKind<Msg>, new: &ElementKind<Msg>) -> Invalidation {
    let (old, new) = (kind_facts(old), kind_facts(new));
    let mut bits = Invalidation::NONE;
    if old.text != new.text {
        bits |= LAYOUT_PAINT;
    }
    if old.pressable != new.pressable {
        bits |= Invalidation::PAINT;
    }
    if old.placement != new.placement || old.popup != new.popup {
        bits |= Invalidation::LAYOUT;
    }
    if old.scrim != new.scrim
        || old.paint_key != new.paint_key
        || old.focusable != new.focusable
        || old.input_text != new.input_text
    {
        bits |= Invalidation::PAINT;
    }
    // `tag` bằng nhau (tiền điều kiện của `classify`) nên hai bên cùng là `TabBar` hoặc cùng không.
    if let (Some(old), Some(new)) = (old.tab_bar, new.tab_bar) {
        bits |= classify_tab_bar(old, new);
    }
    if let (Some(old), Some(new)) = (old.list_entry, new.list_entry) {
        bits |= classify_list_entry(old, new);
    }
    if old.virtual_list != new.virtual_list {
        bits |= LAYOUT_PAINT;
    }
    if old.split != new.split {
        bits |= Invalidation::LAYOUT;
    }
    if old.dock != new.dock {
        bits |= Invalidation::LAYOUT;
    }
    if old.splitter != new.splitter || old.control != new.control {
        bits |= Invalidation::PAINT;
    }
    if let (Some(old), Some(new)) = (&old.area, &new.area) {
        if old.shown != new.shown || old.placeholder != new.placeholder || old.wrap != new.wrap {
            bits |= Invalidation::PAINT;
        }
        if old.rows != new.rows {
            bits |= Invalidation::LAYOUT;
        }
    }
    if let (Some(old), Some(new)) = (&old.image, &new.image) {
        if old.size != new.size || old.region != new.region || old.density != new.density {
            bits |= LAYOUT_PAINT;
        }
        if old.texture != new.texture
            || old.fit != new.fit
            || old.sampling != new.sampling
            || old.opacity != new.opacity
        {
            bits |= Invalidation::PAINT;
        }
    }
    bits
}

/// So hai hàng danh sách (U-LIST). Trừ hàng của menu, hàng có chiều cao cố định (`controls.list_row_height`, không đọc chữ)
/// nên **không** bao giờ cho `LAYOUT`; mọi thứ nhìn thấy được (chữ, huy hiệu, chọn, thụt vào, chevron) cho `PAINT`. `key` là id (không
/// phân loại); `on_select`, `on_activate`, `on_toggle` chỉ dùng khi định tuyến input (chỉ mục input dựng lại mỗi khung) nên
/// không bit nào, kể cả khi `Some` ↔ `None` (không đổi hình hay vùng bấm). Đổi giữa tiêu đề và mục (cùng khoá) là `PAINT`.
///
/// `match` và destructuring đầy đủ: thêm trường vào `ListItem`, `ListHeader` hay biến thể vào `ListEntry` mà chưa phân loại
/// thì không biên dịch được. Chi phí O(độ dài chữ được so), không cấp phát.
fn classify_list_entry<Msg>(old: &ListEntry<Msg>, new: &ListEntry<Msg>) -> Invalidation {
    match (old, new) {
        (ListEntry::Header(old), ListEntry::Header(new)) => {
            let ListHeader {
                key: _,
                title: old_title,
                collapsed: old_collapsed,
                on_toggle: _,
            } = old;
            let ListHeader {
                key: _,
                title: new_title,
                collapsed: new_collapsed,
                on_toggle: _,
            } = new;
            if old_title != new_title || old_collapsed != new_collapsed {
                Invalidation::PAINT
            } else {
                Invalidation::NONE
            }
        }
        (
            ListEntry::Item {
                item: old,
                grouped: old_grouped,
            },
            ListEntry::Item {
                item: new,
                grouped: new_grouped,
            },
        ) => {
            let ListItem {
                key: _,
                primary: old_primary,
                secondary: old_secondary,
                leading: old_leading,
                trailing: old_trailing,
                selected: old_selected,
                on_select: _,
                on_activate: _,
                on_context_menu: _,
            } = old;
            let ListItem {
                key: _,
                primary: new_primary,
                secondary: new_secondary,
                leading: new_leading,
                trailing: new_trailing,
                selected: new_selected,
                on_select: _,
                on_activate: _,
                on_context_menu: _,
            } = new;
            if old_primary != new_primary
                || old_secondary != new_secondary
                || old_leading != new_leading
                || old_trailing != new_trailing
                || old_selected != new_selected
                || old_grouped != new_grouped
            {
                Invalidation::PAINT
            } else {
                Invalidation::NONE
            }
        }
        (ListEntry::Cells(old), ListEntry::Cells(new)) => {
            let TableRow {
                key: _,
                cells: old_cells,
                selected: old_selected,
                on_select: _,
                on_activate: _,
                on_context_menu: _,
                slots: old_slots,
                widgets: _,
            } = old;
            let TableRow {
                key: _,
                cells: new_cells,
                selected: new_selected,
                on_select: _,
                on_activate: _,
                on_context_menu: _,
                slots: new_slots,
                widgets: _,
            } = new;
            if old_slots != new_slots || old_cells != new_cells || old_selected != new_selected {
                Invalidation::PAINT
            } else {
                Invalidation::NONE
            }
        }
        (ListEntry::Menu(old), ListEntry::Menu(new)) => {
            let MenuItem {
                key: _,
                label: old_label,
                on_select: _,
                // Đi qua `StyleProps::disabled` của hàng.
                enabled: _,
                selected: old_selected,
            } = old;
            let MenuItem {
                key: _,
                label: new_label,
                on_select: _,
                enabled: _,
                selected: new_selected,
            } = new;
            if old_label != new_label {
                LAYOUT_PAINT
            } else if old_selected != new_selected {
                Invalidation::PAINT
            } else {
                Invalidation::NONE
            }
        }
        (ListEntry::Separator(_), ListEntry::Separator(_)) => Invalidation::NONE,
        // Hàng của menu có bề rộng tự nhiên, đường ngăn có chiều cao riêng.
        (ListEntry::Menu(_) | ListEntry::Separator(_), _)
        | (_, ListEntry::Menu(_) | ListEntry::Separator(_)) => LAYOUT_PAINT,
        (ListEntry::Header(_), ListEntry::Item { .. } | ListEntry::Cells(_))
        | (ListEntry::Item { .. }, ListEntry::Header(_) | ListEntry::Cells(_))
        | (ListEntry::Cells(_), ListEntry::Header(_) | ListEntry::Item { .. }) => {
            Invalidation::PAINT
        }
    }
}

/// So hai thanh tab. `tabs` (số tab, thứ tự, khoá) và bề rộng tab đổi hình học bên trong node ⇒ `LAYOUT | PAINT`;
/// tab được chọn, và nội dung từng tab ⇒ `PAINT` (bề rộng tab không phụ thuộc nhãn hay huy hiệu).
///
/// Chi phí O(T + Bₜ), không cấp phát: T = `min(old.tabs.len(), new.tabs.len())` cặp tab ghép theo chỉ số (không
/// dừng sớm, kể cả khi đã có đủ `LAYOUT | PAINT`), Bₜ = tổng số byte của khoá, nhãn và chuỗi huy hiệu được so (xem mục
/// "Chi phí" của module).
fn classify_tab_bar<Msg>(old: &TabBar<Msg>, new: &TabBar<Msg>) -> Invalidation {
    let TabBar {
        tabs: old_tabs,
        selected: old_selected,
        // Suy ra từ `selected` và `tabs` (cả hai đã được so): không cần so riêng.
        selected_index: _,
        min_width: old_min,
        max_width: old_max,
    } = old;
    let TabBar {
        tabs: new_tabs,
        selected: new_selected,
        selected_index: _,
        min_width: new_min,
        max_width: new_max,
    } = new;
    let mut bits = Invalidation::NONE;
    if old_min != new_min || old_max != new_max || old_tabs.len() != new_tabs.len() {
        bits |= LAYOUT_PAINT;
    }
    if old_selected != new_selected {
        bits |= Invalidation::PAINT;
    }
    for (old_tab, new_tab) in old_tabs.iter().zip(new_tabs) {
        bits |= classify_tab(old_tab, new_tab);
    }
    bits
}

/// So hai tab ở cùng chỉ số. Không so giá trị `Msg` của `on_select`/`on_close` (như `Button.on_press`).
fn classify_tab<Msg>(old: &Tab<Msg>, new: &Tab<Msg>) -> Invalidation {
    let Tab {
        key: old_key,
        label: old_label,
        status: old_status,
        on_select: _,
        on_close: old_close,
    } = old;
    let Tab {
        key: new_key,
        label: new_label,
        status: new_status,
        on_select: _,
        on_close: new_close,
    } = new;
    let mut bits = Invalidation::NONE;
    // Khoá khác tại cùng chỉ số: tab khác danh tính (đổi thứ tự hoặc thay tab), kéo theo vị trí và cuộn.
    if old_key != new_key {
        bits |= LAYOUT_PAINT;
    }
    // `status` so cả huy hiệu: trường mới của `StatusBadge` tự được tính (qua `PartialEq` dẫn xuất).
    if old_label != new_label
        || old_status != new_status
        || old_close.is_some() != new_close.is_some()
    {
        bits |= Invalidation::PAINT;
    }
    bits
}

fn classify_layout(old: &LayoutProps, new: &LayoutProps) -> Invalidation {
    let LayoutProps {
        width: old_width,
        height: old_height,
        min: old_min,
        max: old_max,
        padding: old_padding,
        gap: old_gap,
        align: old_align,
        justify: old_justify,
    } = old;
    let LayoutProps {
        width: new_width,
        height: new_height,
        min: new_min,
        max: new_max,
        padding: new_padding,
        gap: new_gap,
        align: new_align,
        justify: new_justify,
    } = new;
    if old_width != new_width
        || old_height != new_height
        || old_min != new_min
        || old_max != new_max
        || old_padding != new_padding
        || old_gap != new_gap
        || old_align != new_align
        || old_justify != new_justify
    {
        Invalidation::LAYOUT
    } else {
        Invalidation::NONE
    }
}

fn classify_style(old: &StyleProps, new: &StyleProps) -> Invalidation {
    let StyleProps {
        text: old_text,
        font_weight: old_font_weight,
        font_style: old_font_style,
        color: old_color,
        surface: old_surface,
        border: old_border,
        radius: old_radius,
        tone: old_tone,
        wrap: old_wrap,
        disabled: old_disabled,
    } = old;
    let StyleProps {
        text: new_text,
        font_weight: new_font_weight,
        font_style: new_font_style,
        color: new_color,
        surface: new_surface,
        border: new_border,
        radius: new_radius,
        tone: new_tone,
        wrap: new_wrap,
        disabled: new_disabled,
    } = new;
    let mut bits = Invalidation::NONE;
    // Layout đo chữ bằng các trường này (`StyleProps::text_style` và `intrinsic_size` trong `layouts.rs`).
    if old_text != new_text
        || old_font_weight != new_font_weight
        || old_font_style != new_font_style
        || old_wrap != new_wrap
    {
        bits |= LAYOUT_PAINT;
    }
    // Layout không đọc các trường dưới đây; trường nào sau này ảnh hưởng layout thì phải đổi nhánh này.
    if old_color != new_color
        || old_surface != new_surface
        || old_border != new_border
        || old_radius != new_radius
        || old_tone != new_tone
        || old_disabled != new_disabled
    {
        bits |= Invalidation::PAINT;
    }
    bits
}

/// Hai danh sách con có cùng dãy khoá không (cùng độ dài, cùng khoá theo thứ tự; con không khoá là `None`).
///
/// Con có khoá định danh theo khoá, con không khoá theo chỉ số trong các anh em không khoá (quy tắc 2, 3 ở
/// `runtime`), nên tập id con và thứ tự của chúng đổi **khi và chỉ khi** dãy khoá này đổi. Con không khoá bị
/// thay nội dung tại cùng chỉ số là thay đổi của chính con đó, không phải của cha.
fn same_child_keys<Msg>(old: &Element<Msg>, new: &Element<Msg>) -> bool {
    old.children().len() == new.children().len()
        && old
            .children()
            .iter()
            .zip(new.children())
            .all(|(a, b)| a.key() == b.key())
}

/// Phân loại thay đổi của **một** node giữa hai lần `view` (so nông, không đệ quy vào con).
///
/// Tiền điều kiện: `old` và `new` là cùng một `WidgetId` (người gọi ghép theo id). `key` của chính node vì vậy
/// không được so: nó là một phần của id, và quy tắc 1 bỏ qua khoá của gốc.
///
/// Khi `tag` khác, trả về đúng `STRUCTURE` (node bị reset, coi như xoá rồi thêm) và **không** xét thuộc tính
/// khác: state và cây con cũ bị bỏ nên so thuộc tính không còn nghĩa.
///
/// Người gọi: bước áp của `reconcile` (`UiRuntime::apply`), cho mỗi node giữ đời.
///
/// Cặp không đổi thuộc các loại hay gặp nhất đi lối tắt [`unchanged_common`] (không dựng `KindFacts`); mọi cặp khác đi
/// đường đầy đủ [`classify_fields`]. Kết quả luôn là của `classify_fields`: lối tắt chỉ trả `NONE` khi chứng minh
/// được `classify_fields` cũng trả `NONE` (bất biến ở [`unchanged_common`], `debug_assert` ở đây).
pub(crate) fn classify<Msg>(old: &Element<Msg>, new: &Element<Msg>) -> Invalidation {
    if unchanged_common(old, new) {
        debug_assert_eq!(
            classify_fields(old, new),
            Invalidation::NONE,
            "lối tắt của classify trả NONE cho cặp có thay đổi"
        );
        return Invalidation::NONE;
    }
    classify_fields(old, new)
}

/// Lối tắt của [`classify`] cho cặp **không đổi** thuộc các loại hay gặp nhất: nhãn, nút và vùng chứa không có dữ kiện
/// riêng (`Panel`, `Row`, `Column`, `Stack`, `ScrollView`, `ScrollRow`, `List`).
///
/// **Bất biến:** `true` ⇒ `classify_fields(old, new) == NONE`. Lối tắt so **đúng** các giá trị mà `classify_fields`
/// so cho hai loại đó, bằng cùng phép `==`: cùng biến thể (nên cùng `tag`); chữ của nhãn, hay nhãn và `on_press`
/// có/không của nút (`KindFacts::text`, `KindFacts::pressable`; mọi ô khác của `KindFacts` là `None` ở cả hai bên);
/// dãy khoá con ([`same_child_keys`]); cờ padding tường minh; cả [`LayoutProps`] và cả [`StyleProps`] (`==` dẫn xuất
/// là hội của `==` từng trường, đúng phủ định của phép `!=` từng trường ở [`classify_layout`], [`classify_style`]);
/// `InteractionProps` không cho bit nào. Một `f32` là `NaN` làm `==` sai, nên cặp đó đi đường đầy đủ (và nhận bit như
/// trước).
///
/// Sai an toàn: loại khác (canvas, ô nhập, thanh tab, hàng danh sách...), hay bất kỳ giá trị nào khác, thì `false`, và
/// `classify` đi đường đầy đủ. Lối tắt chỉ bỏ việc, không đổi kết quả. Trường mới của `LayoutProps`/`StyleProps` tự vào
/// phép `==` dẫn xuất (chặt hơn, vẫn an toàn); biến thể mới của `ElementKind` rơi vào nhánh `_` (đường đầy đủ, nơi
/// `match` đầy đủ buộc phải phân loại nó).
fn unchanged_common<Msg>(old: &Element<Msg>, new: &Element<Msg>) -> bool {
    let kind_same = match (old.kind(), new.kind()) {
        (ElementKind::Label { text: a }, ElementKind::Label { text: b }) => a == b,
        (
            ElementKind::Button {
                label: a,
                on_press: pa,
            },
            ElementKind::Button {
                label: b,
                on_press: pb,
            },
        ) => a == b && pa.is_some() == pb.is_some(),
        (ElementKind::Panel, ElementKind::Panel)
        | (ElementKind::Row, ElementKind::Row)
        | (ElementKind::Column, ElementKind::Column)
        | (ElementKind::Stack, ElementKind::Stack)
        | (ElementKind::ScrollView, ElementKind::ScrollView)
        | (ElementKind::ScrollRow, ElementKind::ScrollRow)
        | (ElementKind::List, ElementKind::List) => true,
        _ => false,
    };
    kind_same
        && old.has_explicit_padding() == new.has_explicit_padding()
        && old.layout_props() == new.layout_props()
        && old.style_props() == new.style_props()
        && same_child_keys(old, new)
}

/// Đường đầy đủ của [`classify`]: phân loại từng phần (loại, dãy khoá con, padding, layout, kiểu dáng, tương tác).
fn classify_fields<Msg>(old: &Element<Msg>, new: &Element<Msg>) -> Invalidation {
    if old.tag() != new.tag() {
        return Invalidation::STRUCTURE;
    }
    let mut bits = classify_kind(old.kind(), new.kind());
    if !same_child_keys(old, new) {
        bits |= Invalidation::STRUCTURE;
    }
    // Padding đặt tường minh thay padding mặc định của loại widget (`layouts.rs`), nên đổi cờ này đổi layout.
    if old.has_explicit_padding() != new.has_explicit_padding() {
        bits |= Invalidation::LAYOUT;
    }
    bits |= classify_layout(old.layout_props(), new.layout_props());
    bits |= classify_style(old.style_props(), new.style_props());
    bits |= classify_interaction(old.interaction_props(), new.interaction_props());
    bits
}

/// Thuộc tính tương tác: không trường nào được `layout` hay `paint` đọc, nên không bit nào (ghi chú ở tài liệu
/// module). Destructure đủ cả hai phía để trường mới buộc phải được quyết ở đây.
fn classify_interaction(old: &InteractionProps, new: &InteractionProps) -> Invalidation {
    let InteractionProps {
        // Chỉ quyết focus lúc chốt khung; hệ quả đi qua `WidgetState.focused`.
        focusable: _,
        // Chỉ dùng khi định tuyến phím.
        key_capture: _,
        // Hình con trỏ đi tới `UiHost::set_cursor`; đích hover đi qua `WidgetState.hovered`.
        cursor: _,
    } = old;
    let InteractionProps {
        focusable: _,
        key_capture: _,
        cursor: _,
    } = new;
    Invalidation::NONE
}

/// Phân loại thay đổi `WidgetState` của **một** node: state của lần vẽ thành công gần nhất (`old`) so với state hiện tại
/// (`new`), gọi từ `UiRuntime::seal_frame_bits` ngay trước khi vẽ.
///
/// `scroll_offset` cho `LAYOUT | PAINT` (con dời vị trí, không đo lại chữ; **và** là đầu vào vẽ của chính node,
/// ví dụ dải tab của `TabBar`); `hovered`, `pressed` và `focused` cho `PAINT` (lớp trạng thái của nút, vòng
/// focus; layout không đọc chúng); `hover_part` cho `PAINT` (tab dưới con trỏ của `TabBar`: lớp hover và nút đóng).
/// `classify_state` không biết `tag`, nên `LAYOUT | PAINT` là siêu tập an toàn cho cả `ScrollView` lẫn `TabBar`. `edit` và
/// `text_scroll_x` (U8b) cho `PAINT`: chữ, con trỏ, vùng chọn, preedit và cuộn ngang nằm trong rect của ô, layout không đọc.
///
/// Người gọi (U-R2): `UiRuntime::seal_frame_bits` (so bản chụp, bắt mọi đường đổi state). U-R3 có thể chuyển lời gọi
/// vào setter state của runtime (H5). `text_scroll_x` chỉ được ghi **sau** khi vẽ (độ lệch mà lần vẽ đó đã dùng, và nó
/// thành mốc "đã vẽ"), nên ở `UiApp` bit của độ lệch cuộn đến từ khung chữ của chính lần vẽ
/// (`TextFrame::differs_outside_state`), không từ phép so này.
/// `text_scroll_y` và `area_caret` (`TextArea`) cũng chỉ `PAINT`. Chúng được ghi ở hai lúc: sự kiện (con lăn, phím, chuột;
/// trước khi vẽ: phép so này cho bit ở khung kế) và `UiApp::commit_text_frames` (**sau** khi vẽ: độ lệch và khoá đưa con
/// trỏ vào tầm nhìn mà khung vùng đã vẽ; lần ghi đó vào thẳng mốc, nên bit của nó đến từ khung vùng của chính lần vẽ,
/// `AreaFrame::differs_outside_state`).
/// `split_sizes` (U-SPLIT) cho `LAYOUT`: các ô và vạch dời chỗ, còn `split_pane` tự nó không vẽ khác. Ở vạch của `dock`,
/// người gọi đánh dấu thêm `LAYOUT` cho node `dock` (hàm này chỉ thấy một node).
pub(crate) fn classify_state(old: &WidgetState, new: &WidgetState) -> Invalidation {
    let WidgetState {
        scroll_offset: old_scroll,
        hovered: old_hovered,
        pressed: old_pressed,
        focused: old_focused,
        hover_part: old_part,
        edit: old_edit,
        text_scroll_x: old_text_scroll,
        active_item: old_active,
        text_scroll_y: old_scroll_y,
        area_caret: old_area_caret,
        split_sizes: old_split,
        drop_preview: old_preview,
    } = old;
    let WidgetState {
        scroll_offset: new_scroll,
        hovered: new_hovered,
        pressed: new_pressed,
        focused: new_focused,
        hover_part: new_part,
        edit: new_edit,
        text_scroll_x: new_text_scroll,
        active_item: new_active,
        text_scroll_y: new_scroll_y,
        area_caret: new_area_caret,
        split_sizes: new_split,
        drop_preview: new_preview,
    } = new;
    let mut bits = Invalidation::NONE;
    if old_scroll != new_scroll {
        bits |= LAYOUT_PAINT;
    }
    if old_split != new_split {
        bits |= Invalidation::LAYOUT;
    }
    if old_hovered != new_hovered
        || old_pressed != new_pressed
        || old_focused != new_focused
        || old_part != new_part
        || old_edit != new_edit
        || old_text_scroll != new_text_scroll
        || old_active != new_active
        || old_scroll_y != new_scroll_y
        || old_area_caret != new_area_caret
        || old_preview != new_preview
    {
        bits |= Invalidation::PAINT;
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::kinds::virtual_list::VirtualRow;
    use crate::components::{BorderRole, KeyCapture, SurfaceRole, TextRole, Tone};
    use crate::engine::display_list::DisplayList;
    use crate::engine::geometry::{Point, Rect, Size};
    use crate::engine::input::CursorIcon;
    use crate::engine::text::{FontStyle, FontWeight};
    use crate::icons::Icon;
    use crate::layouts::{Align, Insets, Justify, Length};
    use crate::text_edit::TextEditState;
    use crate::themes::ColorRole;
    use crate::widgets::popup::Popup;
    use crate::widgets::radio::RadioGroup;
    use crate::widgets::tabs::StatusBadge;
    use std::collections::BTreeSet;
    use std::time::{Duration, Instant};

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        A,
        B,
    }

    type El = Element<Msg>;

    const NONE: Invalidation = Invalidation::NONE;
    const PAINT: Invalidation = Invalidation::PAINT;
    const LAYOUT: Invalidation = Invalidation::LAYOUT;
    const STRUCTURE: Invalidation = Invalidation::STRUCTURE;

    // -----------------------------------------------------------------------------------------
    // Kiểu `Invalidation`
    // -----------------------------------------------------------------------------------------

    const SINGLE_BITS: [Invalidation; 4] = [
        Invalidation::PAINT,
        Invalidation::COMPOSITE,
        Invalidation::LAYOUT,
        Invalidation::STRUCTURE,
    ];

    #[test]
    fn invalidation_is_one_byte_copy_and_default_is_none() {
        assert_eq!(size_of::<Invalidation>(), 1);
        assert_eq!(Invalidation::default(), Invalidation::NONE);
        assert!(Invalidation::NONE.is_empty());
    }

    #[test]
    fn the_four_bits_are_distinct_and_independent() {
        for (i, a) in SINGLE_BITS.iter().enumerate() {
            assert!(!a.is_empty());
            for (j, b) in SINGLE_BITS.iter().enumerate() {
                assert_eq!(a.intersects(*b), i == j, "{a:?} cắt {b:?}");
                assert_eq!(a.contains(*b), i == j, "{a:?} chứa {b:?}");
            }
        }
    }

    #[test]
    fn union_contains_and_intersects_behave_like_set_operations() {
        let lp = Invalidation::LAYOUT | Invalidation::PAINT;
        assert!(lp.contains(Invalidation::LAYOUT));
        assert!(lp.contains(Invalidation::PAINT));
        assert!(lp.contains(lp));
        assert!(!lp.contains(Invalidation::STRUCTURE));
        assert!(!lp.contains(Invalidation::LAYOUT | Invalidation::STRUCTURE));
        assert!(lp.intersects(Invalidation::LAYOUT | Invalidation::STRUCTURE));
        assert!(!lp.intersects(Invalidation::STRUCTURE | Invalidation::COMPOSITE));
        assert!(lp.contains(Invalidation::NONE), "tập rỗng luôn là con");
        assert!(!lp.intersects(Invalidation::NONE));
        assert_eq!(lp.union(Invalidation::NONE), lp);
        assert_eq!(lp | lp, lp, "idempotent");
        assert_eq!(
            Invalidation::LAYOUT | Invalidation::PAINT,
            Invalidation::PAINT | Invalidation::LAYOUT,
            "giao hoán"
        );
        let mut acc = Invalidation::NONE;
        acc |= Invalidation::PAINT;
        acc |= Invalidation::COMPOSITE;
        assert_eq!(acc, Invalidation::PAINT.union(Invalidation::COMPOSITE));
    }

    #[test]
    fn const_fns_work_in_const_context() {
        const BOTH: Invalidation = Invalidation::PAINT.union(Invalidation::LAYOUT);
        const HAS_PAINT: bool = BOTH.contains(Invalidation::PAINT);
        const HITS: bool = BOTH.intersects(Invalidation::STRUCTURE);
        const EMPTY: bool = Invalidation::NONE.is_empty();
        assert_eq!((HAS_PAINT, HITS, EMPTY), (true, false, true));
    }

    #[test]
    fn debug_prints_bit_names() {
        assert_eq!(format!("{:?}", Invalidation::NONE), "NONE");
        assert_eq!(format!("{:?}", Invalidation::PAINT), "PAINT");
        assert_eq!(
            format!("{:?}", Invalidation::STRUCTURE | Invalidation::PAINT),
            "PAINT | STRUCTURE"
        );
        assert_eq!(
            format!(
                "{:?}",
                Invalidation::PAINT
                    | Invalidation::COMPOSITE
                    | Invalidation::LAYOUT
                    | Invalidation::STRUCTURE
            ),
            "PAINT | COMPOSITE | LAYOUT | STRUCTURE"
        );
    }

    // -----------------------------------------------------------------------------------------
    // Bảng QĐ-2: mỗi thuộc tính một dòng
    // -----------------------------------------------------------------------------------------

    /// Một dòng của bảng: thuộc tính (tên ổn định, dùng cho kiểm độ phủ), hai phần tử, bit mong đợi.
    struct Row {
        field: &'static str,
        old: El,
        new: El,
        expect: Invalidation,
    }

    fn row(field: &'static str, old: El, new: El, expect: Invalidation) -> Row {
        Row {
            field,
            old,
            new,
            expect,
        }
    }

    fn modal(placement: Placement, scrim: bool) -> El {
        let m = crate::widgets::modal::Modal::new(Element::label("c")).placement(placement);
        Element::modal(m.scrim(scrim))
    }

    fn modal_with(
        f: impl FnOnce(crate::widgets::modal::Modal<Msg>) -> crate::widgets::modal::Modal<Msg>,
    ) -> El {
        Element::modal(f(crate::widgets::modal::Modal::new(Element::label("c"))))
    }

    /// Popup neo vào widget khoá `anchor`, sửa bằng `f`.
    fn popup(anchor: &str, f: impl FnOnce(Popup<Msg>) -> Popup<Msg>) -> El {
        Element::popup(f(Popup::new(
            Anchor::Widget(crate::id::Key::new(anchor)),
            Element::label("c"),
        )))
    }

    fn popup_rows() -> Vec<Row> {
        let at = |x| {
            let point = crate::engine::geometry::Point::new(x, 0.0);
            Element::popup(Popup::new(Anchor::Point(point), Element::label("c")))
        };
        let plain = || popup("a", |p| p);
        vec![
            row("kind.popup.anchor", plain(), popup("b", |p| p), LAYOUT),
            row("kind.popup.anchor", plain(), at(1.0), LAYOUT),
            row("kind.popup.anchor", at(1.0), at(2.0), LAYOUT),
            row(
                "kind.popup.match_width",
                plain(),
                popup("a", |p| p.match_width(true)),
                LAYOUT,
            ),
            row(
                "kind.popup.on_dismiss",
                plain(),
                popup("a", |p| p.on_dismiss(Msg::A)),
                NONE,
            ),
            row(
                "kind.popup.initial_focus",
                plain(),
                popup("a", |p| p.initial_focus("x")),
                NONE,
            ),
        ]
    }

    fn canvas() -> Canvas<Msg> {
        Canvas::new(|_| DisplayList::new())
    }

    fn unpressable_button(label: &str) -> El {
        Element::new(ElementKind::Button {
            label: label.to_owned(),
            on_press: None,
        })
    }

    /// Thanh tab có các tab theo `keys` (nhãn `Tab <khoá>`; `Msg::A` khi chọn, `Msg::B` khi đóng).
    fn tab_bar(keys: &[&str]) -> TabBar<Msg> {
        TabBar::new(
            keys.iter()
                .map(|k| Tab::new(*k, format!("Tab {k}"), Msg::A).closable(Msg::B))
                .collect(),
        )
    }

    fn tab_bar_el(bar: TabBar<Msg>) -> El {
        Element::tab_bar(bar)
    }

    /// Tên các trường của `Tab` (destructure đủ: thêm trường mà chưa phân loại thì không biên dịch).
    fn tab_fields(tab: &Tab<Msg>) -> [&'static str; 5] {
        let Tab {
            key: _,
            label: _,
            status: _,
            on_select: _,
            on_close: _,
        } = tab;
        [
            "tab.key",
            "tab.label",
            "tab.status",
            "tab.on_select",
            "tab.on_close",
        ]
    }

    /// Tên các trường của `StatusBadge`.
    fn badge_fields(badge: &StatusBadge) -> [&'static str; 4] {
        let StatusBadge {
            icon: _,
            text: _,
            color: _,
            label: _,
        } = badge;
        [
            "tab.status.icon",
            "tab.status.text",
            "tab.status.color",
            "tab.status.label",
        ]
    }

    /// Một phần tử mỗi biến thể của `ElementKind`.
    fn samples() -> Vec<El> {
        vec![
            Element::label("x"),
            Element::button("x", Msg::A),
            Element::panel(vec![]),
            Element::row(vec![]),
            Element::column(vec![]),
            Element::stack(vec![]),
            Element::scroll_view(vec![]),
            Element::scroll_row(vec![]),
            modal(Placement::Center, true),
            Element::canvas(canvas()),
            Element::tab_bar(tab_bar(&["a", "b"])),
            text_input(|t| t),
            Element::list(list_view(false)),
            text_area(|t| t),
            list_entry_el(item_entry("a")),
            virtual_list(|l| l),
            split(SplitAxis::Row, 100.0, 48.0, false),
            Element::new(ElementKind::Splitter(SplitAxis::Row)),
            image(|i| i),
            Element::new(ElementKind::Table),
            checkbox("a", CheckState::Unchecked, Msg::A),
            switch("a", false, Msg::A),
            progress(0.5),
            radio_group(&["a", "b"], Some(0)),
            radio("a", false),
            slider(0.5, |s| s),
            dock(0.5, 120.0),
            popup("a", |p| p),
        ]
    }

    /// Ảnh giữ chỗ 40×20, sửa bằng `f`.
    fn image(f: impl FnOnce(Image) -> Image) -> El {
        image_of(ImageSource::placeholder(40, 20), f)
    }

    fn image_of(source: ImageSource, f: impl FnOnce(Image) -> Image) -> El {
        Element::image(f(Image::new(source)))
    }

    /// Danh sách ảo 10 hàng cao 28 (closure mới mỗi lần gọi), sửa bằng `f`.
    fn virtual_list(f: impl FnOnce(VirtualList<Msg>) -> VirtualList<Msg>) -> El {
        virtual_rows(10, 28.0, f)
    }

    fn virtual_rows(
        total: usize,
        height: f32,
        f: impl FnOnce(VirtualList<Msg>) -> VirtualList<Msg>,
    ) -> El {
        Element::virtual_list(f(VirtualList::new(
            total,
            RowHeight::Fixed(height),
            |i| crate::id::Key::new(format!("k{i}")),
            |i| VirtualRow::Item {
                item: ListItem::new(format!("k{i}"), "Mục", Msg::A),
                header: None,
            },
        )))
    }

    /// Ô nhiều dòng (`value` "v", `on_change` mới mỗi lần gọi), sửa bằng `f`.
    fn text_area(f: impl FnOnce(TextArea<Msg>) -> TextArea<Msg>) -> El {
        Element::text_area(f(TextArea::new("v", |_| Msg::A)))
    }

    /// Ô nhập văn bản (`value` "v", `on_change` mới mỗi lần gọi), sửa bằng `f`.
    fn text_input(f: impl FnOnce(TextInput<Msg>) -> TextInput<Msg>) -> El {
        Element::text_input(f(TextInput::new("v", |_| Msg::A)))
    }

    /// Tên các trường của từng biến thể; destructure đầy đủ nên thêm biến thể/trường mà không cập nhật đây thì
    /// không biên dịch được, và `table_covers_every_field` buộc có hàng test tương ứng.
    fn kind_fields(kind: &ElementKind<Msg>) -> &'static [&'static str] {
        match kind {
            ElementKind::Label { text: _ } => &["kind.label.text"],
            ElementKind::Button {
                label: _,
                on_press: _,
            } => &["kind.button.label", "kind.button.on_press"],
            ElementKind::Modal {
                on_dismiss: _,
                placement: _,
                scrim: _,
                initial_focus: _,
            } => &[
                "kind.modal.on_dismiss",
                "kind.modal.placement",
                "kind.modal.scrim",
                "kind.modal.initial_focus",
            ],
            ElementKind::Popup {
                anchor: _,
                on_dismiss: _,
                initial_focus: _,
                match_width: _,
            } => &[
                "kind.popup.anchor",
                "kind.popup.on_dismiss",
                "kind.popup.initial_focus",
                "kind.popup.match_width",
            ],
            ElementKind::Canvas { canvas } => {
                let Canvas {
                    painter: _,
                    on_event: _,
                    focusable: _,
                    key_capture: _,
                    ime_area: _,
                    cursor: _,
                    paint_key: _,
                } = canvas;
                &[
                    "kind.canvas.painter",
                    "kind.canvas.on_event",
                    "kind.canvas.focusable",
                    "kind.canvas.key_capture",
                    "kind.canvas.ime_area",
                    "kind.canvas.cursor",
                    "kind.canvas.paint_key",
                ]
            }
            ElementKind::TabBar(bar) => {
                let TabBar {
                    tabs: _,
                    selected: _,
                    // Suy ra từ `selected` và `tabs`, không phải thuộc tính riêng.
                    selected_index: _,
                    min_width: _,
                    max_width: _,
                } = bar;
                &[
                    "kind.tab_bar.tabs.count",
                    "kind.tab_bar.selected",
                    "kind.tab_bar.min_width",
                    "kind.tab_bar.max_width",
                ]
            }
            ElementKind::TextArea(area) => {
                let TextArea {
                    value: _,
                    on_change: _,
                    on_submit: _,
                    placeholder: _,
                    wrap: _,
                    min_rows: _,
                    max_rows: _,
                    max_bytes: _,
                } = area;
                &[
                    "kind.text_area.value",
                    "kind.text_area.on_change",
                    "kind.text_area.on_submit",
                    "kind.text_area.placeholder",
                    "kind.text_area.wrap",
                    "kind.text_area.min_rows",
                    "kind.text_area.max_rows",
                    "kind.text_area.max_bytes",
                ]
            }
            ElementKind::TextInput(input) => {
                let TextInput {
                    value: _,
                    on_change: _,
                    on_submit: _,
                    on_cancel: _,
                    placeholder: _,
                    max_len: _,
                    masked: _,
                } = input;
                &[
                    "kind.text_input.value",
                    "kind.text_input.on_change",
                    "kind.text_input.on_submit",
                    "kind.text_input.on_cancel",
                    "kind.text_input.placeholder",
                    "kind.text_input.max_len",
                    "kind.text_input.masked",
                ]
            }
            ElementKind::ListEntry(entry) => match entry {
                ListEntry::Header(header) => {
                    let ListHeader {
                        key: _,
                        title: _,
                        collapsed: _,
                        on_toggle: _,
                    } = header;
                    &[
                        "list.header.title",
                        "list.header.collapsed",
                        "list.header.on_toggle",
                    ]
                }
                ListEntry::Item { item, grouped: _ } => {
                    let ListItem {
                        key: _,
                        primary: _,
                        secondary: _,
                        leading: _,
                        trailing: _,
                        selected: _,
                        on_select: _,
                        on_activate: _,
                        on_context_menu: _,
                    } = item;
                    &[
                        "list.item.primary",
                        "list.item.secondary",
                        "list.item.leading",
                        "list.item.trailing",
                        "list.item.selected",
                        "list.item.on_select",
                        "list.item.on_activate",
                        "list.item.on_context_menu",
                        "list.item.grouped",
                    ]
                }
                ListEntry::Menu(item) => {
                    let MenuItem {
                        key: _,
                        label: _,
                        on_select: _,
                        enabled: _,
                        selected: _,
                    } = item;
                    &[
                        "list.menu.label",
                        "list.menu.on_select",
                        "list.menu.enabled",
                        "list.menu.selected",
                    ]
                }
                ListEntry::Separator(_) => &[],
                ListEntry::Cells(row) => {
                    let TableRow {
                        key: _,
                        cells: _,
                        selected: _,
                        on_select: _,
                        on_activate: _,
                        on_context_menu: _,
                        slots: _,
                        widgets: _,
                    } = row;
                    &[
                        "list.cells.slots",
                        "list.cells.widgets",
                        "list.cells.cells",
                        "list.cells.selected",
                        "list.cells.on_select",
                        "list.cells.on_activate",
                        "list.cells.on_context_menu",
                    ]
                }
            },
            ElementKind::Panel
            | ElementKind::Row
            | ElementKind::Column
            | ElementKind::Stack
            | ElementKind::List
            | ElementKind::Table
            | ElementKind::ScrollView
            | ElementKind::ScrollRow => &[],
            ElementKind::Image(image) => {
                let Image {
                    source: _,
                    fit: _,
                    sampling: _,
                    opacity: _,
                } = image;
                &[
                    "image.source",
                    "image.fit",
                    "image.sampling",
                    "image.opacity",
                ]
            }
            ElementKind::VirtualList(list) => {
                let VirtualList {
                    total: _,
                    row_height: _,
                    key_of: _,
                    row: _,
                    overscan: _,
                    first_selected: _,
                    index_of: _,
                } = list;
                &[
                    "virtual_list.total",
                    "virtual_list.row_height",
                    "virtual_list.key_of",
                    "virtual_list.row",
                    "virtual_list.overscan",
                    "virtual_list.first_selected",
                    "virtual_list.index_of",
                ]
            }
            ElementKind::SplitPane(spec) => {
                let SplitSpec {
                    axis: _,
                    panes: _,
                    on_resize: _,
                    live: _,
                } = spec;
                &[
                    "kind.split_pane.axis",
                    "kind.split_pane.panes",
                    "kind.split_pane.on_resize",
                    "kind.split_pane.live",
                ]
            }
            ElementKind::Switch(switch) => {
                let Switch {
                    label: _,
                    on: _,
                    on_toggle: _,
                } = switch;
                &[
                    "kind.switch.label",
                    "kind.switch.on",
                    "kind.switch.on_toggle",
                ]
            }
            ElementKind::ProgressBar(progress) => {
                let ProgressBar { value: _ } = progress;
                &["kind.progress_bar.value"]
            }
            ElementKind::RadioGroup(spec) => {
                let RadioSpec {
                    count: _,
                    selected: _,
                    on_select: _,
                } = spec;
                &[
                    "kind.radio_group.count",
                    "kind.radio_group.selected",
                    "kind.radio_group.on_select",
                ]
            }
            ElementKind::Radio(radio) => {
                let Radio {
                    label: _,
                    selected: _,
                } = radio;
                &["kind.radio.label", "kind.radio.selected"]
            }
            ElementKind::Slider(slider) => {
                let Slider {
                    value: _,
                    min: _,
                    max: _,
                    step: _,
                    on_change: _,
                } = slider;
                &[
                    "kind.slider.value",
                    "kind.slider.min",
                    "kind.slider.max",
                    "kind.slider.step",
                    "kind.slider.on_change",
                ]
            }
            ElementKind::Splitter(_) => &["kind.splitter.axis"],
            ElementKind::Checkbox(checkbox) => {
                let Checkbox {
                    label: _,
                    state: _,
                    on_toggle: _,
                } = checkbox;
                &[
                    "kind.checkbox.label",
                    "kind.checkbox.state",
                    "kind.checkbox.on_toggle",
                ]
            }
            ElementKind::Dock(parts) => {
                let DockParts {
                    cells: _,
                    min_group: _,
                    on_action: _,
                } = parts;
                &[
                    "kind.dock.cells",
                    "kind.dock.min_group",
                    "kind.dock.on_action",
                ]
            }
        }
    }

    fn style_fields(style: &StyleProps) -> [&'static str; 10] {
        let StyleProps {
            text: _,
            font_weight: _,
            font_style: _,
            color: _,
            surface: _,
            border: _,
            radius: _,
            tone: _,
            wrap: _,
            disabled: _,
        } = style;
        [
            "style.text",
            "style.font_weight",
            "style.font_style",
            "style.color",
            "style.surface",
            "style.border",
            "style.radius",
            "style.tone",
            "style.wrap",
            "style.disabled",
        ]
    }

    fn layout_fields(layout: &LayoutProps) -> [&'static str; 8] {
        let LayoutProps {
            width: _,
            height: _,
            min: _,
            max: _,
            padding: _,
            gap: _,
            align: _,
            justify: _,
        } = layout;
        [
            "layout.width",
            "layout.height",
            "layout.min",
            "layout.max",
            "layout.padding",
            "layout.gap",
            "layout.align",
            "layout.justify",
        ]
    }

    fn interaction_fields(interaction: &InteractionProps) -> [&'static str; 3] {
        let InteractionProps {
            focusable: _,
            key_capture: _,
            cursor: _,
        } = interaction;
        [
            "interaction.focusable",
            "interaction.key_capture",
            "interaction.cursor",
        ]
    }

    fn state_fields(state: &WidgetState) -> [&'static str; 12] {
        let WidgetState {
            scroll_offset: _,
            hovered: _,
            pressed: _,
            focused: _,
            hover_part: _,
            edit: _,
            text_scroll_x: _,
            active_item: _,
            text_scroll_y: _,
            area_caret: _,
            split_sizes: _,
            drop_preview: _,
        } = state;
        [
            "state.scroll_offset",
            "state.hovered",
            "state.pressed",
            "state.focused",
            "state.hover_part",
            "state.edit",
            "state.text_scroll_x",
            "state.active_item",
            "state.text_scroll_y",
            "state.area_caret",
            "state.split_sizes",
            "state.drop_preview",
        ]
    }

    /// Phần tử gốc của `Element` (trường riêng, đã có người gác ở `components::tests`) và những gì nằm ngoài
    /// destructuring: tag, khoá, danh sách con, cờ padding.
    const ELEMENT_FIELDS: [&str; 5] = [
        "element.tag",
        "element.key",
        "element.children.add",
        "element.children.order",
        "element.padding_set",
    ];

    fn element_rows() -> Vec<Row> {
        let base = || El::column(vec![Element::label("a").with_key("a")]);
        let two = || {
            El::column(vec![
                Element::label("a").with_key("a"),
                Element::label("b").with_key("b"),
            ])
        };
        let swapped = || {
            El::column(vec![
                Element::label("b").with_key("b"),
                Element::label("a").with_key("a"),
            ])
        };
        vec![
            row(
                "element.tag",
                Element::label("x"),
                unpressable_button("x"),
                STRUCTURE,
            ),
            // `tag` khác thì không xét thuộc tính khác: vẫn chỉ `STRUCTURE`.
            row(
                "element.tag",
                Element::panel(vec![]),
                Element::row(vec![])
                    .width(Length::Fixed(3.0))
                    .color(ColorRole::Primary),
                STRUCTURE,
            ),
            // `key` khác ở cùng id: không phân loại (id khác), nên không bit.
            row(
                "element.key",
                Element::label("x"),
                Element::label("x").with_key("k"),
                NONE,
            ),
            row(
                "element.key",
                Element::label("x").with_key("k1"),
                Element::label("x").with_key("k2"),
                NONE,
            ),
            row("element.children.add", base(), two(), STRUCTURE),
            row("element.children.add", two(), base(), STRUCTURE),
            row(
                "element.children.add",
                El::column(vec![Element::label("a")]),
                El::column(vec![Element::label("a"), Element::label("b")]),
                STRUCTURE,
            ),
            row("element.children.order", two(), swapped(), STRUCTURE),
            row(
                "element.children.order",
                El::column(vec![Element::label("a").with_key("a"), Element::label("b")]),
                El::column(vec![Element::label("b"), Element::label("a").with_key("a")]),
                STRUCTURE,
            ),
            // So nông: con đổi thuộc tính hoặc đổi loại tại cùng id là việc của chính con, không phải của cha.
            row(
                "element.children.add",
                El::column(vec![Element::label("a").with_key("a")]),
                El::column(vec![
                    Element::label("zzz")
                        .with_key("a")
                        .color(ColorRole::Primary),
                ]),
                NONE,
            ),
            row(
                "element.children.add",
                El::column(vec![Element::label("a")]),
                El::column(vec![Element::panel(vec![])]),
                NONE,
            ),
            // Cháu đổi (không đệ quy).
            row(
                "element.children.add",
                El::column(vec![El::row(vec![Element::label("a")])]),
                El::column(vec![El::row(vec![
                    Element::label("a"),
                    Element::label("b"),
                ])]),
                NONE,
            ),
            row(
                "element.padding_set",
                El::panel(vec![]),
                El::panel(vec![]).padding(Insets::ZERO),
                LAYOUT,
            ),
        ]
    }

    fn kind_rows() -> Vec<Row> {
        vec![
            row(
                "kind.label.text",
                Element::label("a"),
                Element::label("b"),
                LAYOUT | PAINT,
            ),
            row(
                "kind.label.text",
                Element::label("a"),
                Element::label(""),
                LAYOUT | PAINT,
            ),
            row(
                "kind.button.label",
                Element::button("a", Msg::A),
                Element::button("b", Msg::A),
                LAYOUT | PAINT,
            ),
            row(
                "kind.button.on_press",
                Element::button("a", Msg::A),
                unpressable_button("a"),
                PAINT,
            ),
            row(
                "kind.button.on_press",
                unpressable_button("a"),
                Element::button("a", Msg::A),
                PAINT,
            ),
            // Giá trị `Msg` khác: không bit nào.
            row(
                "kind.button.on_press",
                Element::button("a", Msg::A),
                Element::button("a", Msg::B),
                NONE,
            ),
            // Canvas: chỉ `paint_key` và `focusable` hiệu lực cho bit; closure, con trỏ, phím giữ và vùng IME thì không.
            row(
                "kind.canvas.paint_key",
                Element::canvas(canvas()),
                Element::canvas(canvas().paint_key(1)),
                PAINT,
            ),
            row(
                "kind.canvas.paint_key",
                Element::canvas(canvas().paint_key(1)),
                Element::canvas(canvas().paint_key(2)),
                PAINT,
            ),
            row(
                "kind.canvas.focusable",
                Element::canvas(canvas()),
                Element::canvas(canvas().focusable(true)),
                PAINT,
            ),
            // Mặc định theo `on_event`: thêm bộ nhận làm canvas nhận focus nên đổi hiệu lực.
            row(
                "kind.canvas.on_event",
                Element::canvas(canvas()),
                Element::canvas(canvas().on_event(|_| None)),
                PAINT,
            ),
            // `focusable` tường minh đã chốt hiệu lực: thêm bộ nhận không đổi gì.
            row(
                "kind.canvas.on_event",
                Element::canvas(canvas().focusable(true)),
                Element::canvas(canvas().focusable(true).on_event(|_| Some(Msg::A))),
                NONE,
            ),
            // Closure khác (painter hay bộ nhận): không bit nào (QĐ-6.1: Callback mới không kích hoạt painter).
            row(
                "kind.canvas.painter",
                Element::canvas(canvas()),
                Element::canvas(canvas()),
                NONE,
            ),
            row(
                "kind.canvas.on_event",
                Element::canvas(canvas().on_event(|_| Some(Msg::A))),
                Element::canvas(canvas().on_event(|_| Some(Msg::B))),
                NONE,
            ),
            row(
                "kind.canvas.cursor",
                Element::canvas(canvas()),
                Element::canvas(canvas().cursor(CursorIcon::Text)),
                NONE,
            ),
            // Phím giữ chỉ dùng khi định tuyến phím (như `InteractionProps.key_capture`).
            row(
                "kind.canvas.key_capture",
                Element::canvas(canvas()),
                Element::canvas(canvas().key_capture(KeyCapture::ALL)),
                NONE,
            ),
            row(
                "kind.canvas.key_capture",
                Element::canvas(canvas().key_capture(KeyCapture::NONE.with_tab(true))),
                Element::canvas(canvas().key_capture(KeyCapture::NONE.with_arrows(true))),
                NONE,
            ),
            row(
                "kind.canvas.ime_area",
                Element::canvas(canvas()),
                Element::canvas(
                    canvas().ime_cursor_area(Rect::new(Point::new(1.0, 2.0), Size::new(3.0, 4.0))),
                ),
                NONE,
            ),
            // Cả chữ lẫn `on_press` đổi thì hợp hai bit.
            row(
                "kind.button.on_press",
                Element::button("a", Msg::A),
                unpressable_button("b"),
                LAYOUT | PAINT,
            ),
            row(
                "kind.modal.placement",
                modal(Placement::Center, true),
                modal(Placement::TopCenter { offset: 40.0 }, true),
                LAYOUT,
            ),
            row(
                "kind.modal.placement",
                modal(Placement::TopCenter { offset: 40.0 }, true),
                modal(Placement::TopCenter { offset: 41.0 }, true),
                LAYOUT,
            ),
            row(
                "kind.modal.scrim",
                modal(Placement::Center, true),
                modal(Placement::Center, false),
                PAINT,
            ),
            // `on_dismiss` (có/không, hoặc giá trị `Msg` khác) và `initial_focus` chỉ dùng khi nhấp scrim, Esc hoặc lúc modal mở.
            row(
                "kind.modal.on_dismiss",
                modal_with(|m| m),
                modal_with(|m| m.on_dismiss(Msg::A)),
                NONE,
            ),
            row(
                "kind.modal.on_dismiss",
                modal_with(|m| m.on_dismiss(Msg::A)),
                modal_with(|m| m.on_dismiss(Msg::B)),
                NONE,
            ),
            row(
                "kind.modal.initial_focus",
                modal_with(|m| m),
                modal_with(|m| m.initial_focus("ok")),
                NONE,
            ),
            row(
                "kind.modal.initial_focus",
                modal_with(|m| m.initial_focus("ok")),
                modal_with(|m| m.initial_focus("cancel")),
                NONE,
            ),
            // Ô nhiều dòng: chữ vẽ đổi là `PAINT`; số đoạn (kẹp vào số dòng) đổi là `LAYOUT`; closure thì không bit.
            row(
                "kind.text_area.value",
                text_area(|t| t),
                Element::text_area(TextArea::new("khác", |_| Msg::A)),
                PAINT,
            ),
            row(
                "kind.text_area.value",
                text_area(|t| t.rows(1, 5)),
                Element::text_area(TextArea::new("v\nw", |_| Msg::A).rows(1, 5)),
                LAYOUT | PAINT,
            ),
            // `\r\n` và `\n` cho cùng chữ hiển thị: không bit nào.
            row(
                "kind.text_area.value",
                Element::text_area(TextArea::new("a\nb", |_| Msg::A)),
                Element::text_area(TextArea::new("a\r\nb", |_| Msg::A)),
                NONE,
            ),
            row(
                "kind.text_area.on_change",
                text_area(|t| t),
                text_area(|t| t),
                NONE,
            ),
            row(
                "kind.text_area.on_submit",
                text_area(|t| t),
                text_area(|t| t.on_submit(Msg::A)),
                NONE,
            ),
            row(
                "kind.text_area.placeholder",
                text_area(|t| t),
                text_area(|t| t.placeholder("Ghi chú")),
                PAINT,
            ),
            row(
                "kind.text_area.wrap",
                text_area(|t| t),
                text_area(|t| t.wrap(crate::widgets::text_area::Wrap::None)),
                PAINT,
            ),
            row(
                "kind.text_area.min_rows",
                text_area(|t| t),
                text_area(|t| t.rows(5, 8)),
                LAYOUT,
            ),
            row(
                "kind.text_area.max_rows",
                text_area(|t| t.rows(1, 1)),
                text_area(|t| t.rows(1, 2)),
                NONE,
            ),
            row(
                "kind.text_area.max_bytes",
                text_area(|t| t),
                text_area(|t| t.max_bytes(0)),
                NONE,
            ),
            // Ô nhập văn bản: chữ vẽ đổi là `PAINT` (bề rộng ô không theo chữ); closure, phím giữ, giới hạn thì không bit.
            row(
                "kind.text_input.value",
                text_input(|t| t),
                Element::text_input(TextInput::new("khác", |_| Msg::A)),
                PAINT,
            ),
            row(
                "kind.text_input.value",
                text_input(|t| t),
                Element::text_input(TextInput::new("", |_| Msg::A)),
                PAINT,
            ),
            row(
                "kind.text_input.placeholder",
                text_input(|t| t),
                text_input(|t| t.placeholder("Tên")),
                PAINT,
            ),
            row(
                "kind.text_input.on_change",
                text_input(|t| t),
                text_input(|t| t),
                NONE,
            ),
            row(
                "kind.text_input.on_submit",
                text_input(|t| t),
                text_input(|t| t.on_submit(Msg::A)),
                NONE,
            ),
            row(
                "kind.text_input.on_submit",
                text_input(|t| t.on_submit(Msg::A)),
                text_input(|t| t.on_submit(Msg::B)),
                NONE,
            ),
            row(
                "kind.text_input.on_cancel",
                text_input(|t| t),
                text_input(|t| t.on_cancel(Msg::B)),
                NONE,
            ),
            // `max_len` không cắt `"v"`: chữ hiển thị không đổi, không bit nào.
            row(
                "kind.text_input.max_len",
                text_input(|t| t),
                text_input(|t| t.max_len(3)),
                NONE,
            ),
            // Codex u8b-r4: cùng `value = "abcd"`, giới hạn 2 → 3 đổi chữ hiển thị `ab` → `abc` (đường `paint` công khai
            // vẽ đúng chữ đó): `PAINT`.
            row(
                "kind.text_input.max_len",
                Element::text_input(TextInput::new("abcd", |_| Msg::A).max_len(2)),
                Element::text_input(TextInput::new("abcd", |_| Msg::A).max_len(3)),
                PAINT,
            ),
            row(
                "kind.text_input.max_len",
                Element::text_input(TextInput::new("abcd", |_| Msg::A).max_len(2)),
                Element::text_input(TextInput::new("abcd", |_| Msg::A)),
                PAINT,
            ),
            row(
                "kind.text_input.masked",
                text_input(|t| t),
                text_input(|t| t.masked(true)),
                PAINT,
            ),
            // Hai mật khẩu khác nhau cùng số grapheme vẽ như nhau: không bit nào.
            row(
                "kind.text_input.masked",
                Element::text_input(TextInput::new("ab", |_| Msg::A).masked(true)),
                Element::text_input(TextInput::new("é👩", |_| Msg::A).masked(true)),
                NONE,
            ),
            // Giá trị khác mà chữ hiển thị như nhau (ký tự điều khiển bị loại): không bit nào.
            row(
                "kind.text_input.value",
                Element::text_input(TextInput::new("ab", |_| Msg::A)),
                Element::text_input(TextInput::new("a\nb", |_| Msg::A)),
                NONE,
            ),
        ]
    }

    fn with_tab(f: impl FnOnce(Tab<Msg>) -> Tab<Msg>) -> El {
        let tab = Tab::new("a", "A", Msg::A).closable(Msg::B);
        tab_bar_el(TabBar::new(vec![f(tab), Tab::new("b", "B", Msg::A)]).selected("b"))
    }

    fn badge(icon: Icon, color: ColorRole) -> StatusBadge {
        StatusBadge::new(icon, color, "đang chạy")
    }

    fn tab_bar_rows() -> Vec<Row> {
        let base = || tab_bar_el(tab_bar(&["a", "b"]).selected("a"));
        let tab_row = |field, f: fn(Tab<Msg>) -> Tab<Msg>, expect| {
            row(field, with_tab(|t| t), with_tab(f), expect)
        };
        let with_badge = |b: StatusBadge| with_tab(move |t| t.status(b));
        vec![
            // Số tab, khoá, thứ tự: hình học bên trong node đổi.
            row(
                "kind.tab_bar.tabs.count",
                base(),
                tab_bar_el(tab_bar(&["a", "b", "c"]).selected("a")),
                LAYOUT | PAINT,
            ),
            row(
                "kind.tab_bar.tabs.count",
                tab_bar_el(tab_bar(&["a", "b", "c"]).selected("a")),
                base(),
                LAYOUT | PAINT,
            ),
            row(
                "tab.key",
                base(),
                tab_bar_el(tab_bar(&["a", "z"]).selected("a")),
                LAYOUT | PAINT,
            ),
            row(
                "tab.key",
                base(),
                tab_bar_el(tab_bar(&["b", "a"]).selected("a")),
                LAYOUT | PAINT,
            ),
            row(
                "kind.tab_bar.selected",
                base(),
                tab_bar_el(tab_bar(&["a", "b"]).selected("b")),
                PAINT,
            ),
            row(
                "kind.tab_bar.selected",
                base(),
                tab_bar_el(tab_bar(&["a", "b"])),
                PAINT,
            ),
            row(
                "kind.tab_bar.min_width",
                base(),
                tab_bar_el(tab_bar(&["a", "b"]).selected("a").tab_width(120.0, 220.0)),
                LAYOUT | PAINT,
            ),
            row(
                "kind.tab_bar.max_width",
                base(),
                tab_bar_el(tab_bar(&["a", "b"]).selected("a").tab_width(96.0, 300.0)),
                LAYOUT | PAINT,
            ),
            tab_row(
                "tab.label",
                |t| Tab {
                    label: "Khác".to_owned(),
                    ..t
                },
                PAINT,
            ),
            // `on_select`: giá trị `Msg` khác thì không bit nào.
            tab_row(
                "tab.on_select",
                |t| Tab {
                    on_select: Msg::B,
                    ..t
                },
                NONE,
            ),
            // `on_close`: `Some` ↔ `None` là `PAINT`; giá trị khác thì không bit nào.
            tab_row(
                "tab.on_close",
                |t| Tab {
                    on_close: None,
                    ..t
                },
                PAINT,
            ),
            tab_row(
                "tab.on_close",
                |t| Tab {
                    on_close: Some(Msg::A),
                    ..t
                },
                NONE,
            ),
            row(
                "tab.on_close",
                with_tab(|t| Tab {
                    on_close: None,
                    ..t
                }),
                with_tab(|t| t),
                PAINT,
            ),
            // Huy hiệu: mỗi trường là `PAINT`, thêm/bớt huy hiệu cũng vậy.
            row(
                "tab.status",
                with_tab(|t| t),
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                PAINT,
            ),
            row(
                "tab.status.icon",
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                with_badge(badge(Icon::StatusError, ColorRole::Success)),
                PAINT,
            ),
            row(
                "tab.status.color",
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                with_badge(badge(Icon::StatusWorking, ColorRole::Error)),
                PAINT,
            ),
            row(
                "tab.status.text",
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                with_badge(badge(Icon::StatusWorking, ColorRole::Success).text("!")),
                PAINT,
            ),
            row(
                "tab.status.label",
                with_badge(badge(Icon::StatusWorking, ColorRole::Success)),
                with_badge(StatusBadge::new(
                    Icon::StatusWorking,
                    ColorRole::Success,
                    "khác",
                )),
                PAINT,
            ),
            // Giá trị `Msg` khác ở **mọi** tab (không chỉ một tab như các hàng trên): vẫn không bit nào.
            row(
                "tab.on_select",
                base(),
                tab_bar_el(
                    TabBar::new(vec![
                        Tab::new("a", "Tab a", Msg::B).closable(Msg::B),
                        Tab::new("b", "Tab b", Msg::B).closable(Msg::B),
                    ])
                    .selected("a"),
                ),
                NONE,
            ),
            row(
                "tab.on_close",
                base(),
                tab_bar_el(
                    TabBar::new(vec![
                        Tab::new("a", "Tab a", Msg::A).closable(Msg::A),
                        Tab::new("b", "Tab b", Msg::A).closable(Msg::A),
                    ])
                    .selected("a"),
                ),
                NONE,
            ),
        ]
    }

    fn style_rows() -> Vec<Row> {
        let base = || Element::label("x");
        vec![
            row(
                "style.text",
                base(),
                base().text_role(TextRole::Title),
                LAYOUT | PAINT,
            ),
            row(
                "style.font_weight",
                base(),
                base().font_weight(FontWeight::BOLD),
                LAYOUT | PAINT,
            ),
            row(
                "style.font_weight",
                Element::button("x", Msg::A).font_weight(FontWeight::MEDIUM),
                Element::button("x", Msg::A).font_weight(FontWeight::BOLD),
                LAYOUT | PAINT,
            ),
            row(
                "style.font_style",
                base(),
                base().font_style(FontStyle::Italic),
                LAYOUT | PAINT,
            ),
            row(
                "style.font_style",
                base().font_style(FontStyle::Italic),
                base().font_style(FontStyle::Oblique),
                LAYOUT | PAINT,
            ),
            row("style.wrap", base(), base().wrap(true), LAYOUT | PAINT),
            row(
                "style.color",
                base(),
                base().color(ColorRole::Primary),
                PAINT,
            ),
            row(
                "style.color",
                base().color(ColorRole::Primary),
                base().color(ColorRole::Error),
                PAINT,
            ),
            row(
                "style.surface",
                base(),
                base().surface(SurfaceRole::Primary),
                PAINT,
            ),
            row(
                "style.border",
                base(),
                base().border(BorderRole::Outline),
                PAINT,
            ),
            row("style.radius", base(), base().radius(4.0), PAINT),
            row(
                "style.radius",
                base().radius(4.0),
                base().radius(5.0),
                PAINT,
            ),
            row("style.tone", base(), base().tone(Tone::Danger), PAINT),
            row("style.disabled", base(), base().disabled(true), PAINT),
            // Ô nhập văn bản: màu chữ, con trỏ, vùng chọn, viền theo nền hiệu lực và `color`, nên đổi `surface`/`color`
            // của chính ô phải có `PAINT` như `Label` (sửa r1 của U8b).
            row(
                "style.color",
                text_input(|t| t),
                text_input(|t| t).color(ColorRole::Error),
                PAINT,
            ),
            row(
                "style.color",
                text_input(|t| t).color(ColorRole::Primary),
                text_input(|t| t).color(ColorRole::Error),
                PAINT,
            ),
            row(
                "style.surface",
                text_input(|t| t),
                text_input(|t| t).surface(SurfaceRole::Primary),
                PAINT,
            ),
            row(
                "style.surface",
                text_input(|t| t).surface(SurfaceRole::Primary),
                text_input(|t| t).surface(SurfaceRole::Surface),
                PAINT,
            ),
        ]
    }

    fn layout_rows() -> Vec<Row> {
        let base = || El::column(vec![]);
        vec![
            row(
                "layout.width",
                base(),
                base().width(Length::Fixed(10.0)),
                LAYOUT,
            ),
            row(
                "layout.width",
                base().width(Length::Fill(1.0)),
                base().width(Length::Fill(2.0)),
                LAYOUT,
            ),
            row(
                "layout.height",
                base(),
                base().height(Length::Fill(1.0)),
                LAYOUT,
            ),
            row(
                "layout.min",
                base(),
                base().min_size(Size::new(1.0, 1.0)),
                LAYOUT,
            ),
            row(
                "layout.max",
                base(),
                base().max_size(Size::new(100.0, 100.0)),
                LAYOUT,
            ),
            row(
                "layout.padding",
                base().padding(Insets::symmetric(1.0, 1.0)),
                base().padding(Insets::symmetric(1.0, 2.0)),
                LAYOUT,
            ),
            row("layout.gap", base(), base().gap(2.0), LAYOUT),
            row("layout.align", base(), base().align(Align::Center), LAYOUT),
            row(
                "layout.justify",
                base(),
                base().justify(Justify::End),
                LAYOUT,
            ),
        ]
    }

    /// `InteractionProps`: `layout`/`paint` không đọc trường nào, nên không bit (hệ quả đi qua `WidgetState`).
    fn interaction_rows() -> Vec<Row> {
        let label = || Element::label("x");
        let button = || Element::button("x", Msg::A);
        vec![
            row(
                "interaction.focusable",
                label(),
                label().focusable(true),
                NONE,
            ),
            row(
                "interaction.focusable",
                button(),
                button().focusable(false),
                NONE,
            ),
            row(
                "interaction.key_capture",
                label(),
                label().key_capture(KeyCapture::ALL),
                NONE,
            ),
            row(
                "interaction.key_capture",
                label().key_capture(KeyCapture::NONE.with_tab(true)),
                label().key_capture(KeyCapture::NONE.with_arrows(true)),
                NONE,
            ),
            row(
                "interaction.cursor",
                label(),
                label().cursor_icon(CursorIcon::Text),
                NONE,
            ),
            row(
                "interaction.cursor",
                button().cursor_icon(CursorIcon::Pointer),
                button().cursor_icon(CursorIcon::Text),
                NONE,
            ),
            // Đổi tương tác cùng một thuộc tính vẽ: chỉ bit của thuộc tính vẽ.
            row(
                "interaction.focusable",
                label(),
                label().focusable(true).color(ColorRole::Primary),
                PAINT,
            ),
        ]
    }

    // -----------------------------------------------------------------------------------------
    // Danh sách (U-LIST)
    // -----------------------------------------------------------------------------------------

    fn header_entry() -> ListEntry<Msg> {
        ListEntry::Header(ListHeader {
            key: crate::id::Key::new("h"),
            title: "Nhóm".to_owned(),
            collapsed: false,
            on_toggle: Some(Msg::A),
        })
    }

    fn item_entry(key: &str) -> ListEntry<Msg> {
        ListEntry::Item {
            item: ListItem::new(key, "Mục", Msg::A),
            grouped: false,
        }
    }

    fn list_entry_el(entry: ListEntry<Msg>) -> El {
        Element::new(ElementKind::ListEntry(entry))
    }

    fn cells_entry(f: impl FnOnce(TableRow<Msg>) -> TableRow<Msg>) -> ListEntry<Msg> {
        ListEntry::Cells(f(TableRow::new("a", ["x", "y"], Msg::A)))
    }

    fn menu_entry(
        label: &str,
        on_select: Msg,
        f: impl FnOnce(MenuItem<Msg>) -> MenuItem<Msg>,
    ) -> El {
        list_entry_el(ListEntry::Menu(f(MenuItem::new("a", label, on_select))))
    }

    fn menu_rows() -> Vec<Row> {
        let plain = || menu_entry("x", Msg::A, |i| i);
        let separator = || list_entry_el(ListEntry::Separator(crate::id::Key::new("a")));
        vec![
            row(
                "list.menu.label",
                plain(),
                menu_entry("y", Msg::A, |i| i),
                LAYOUT | PAINT,
            ),
            row(
                "list.menu.selected",
                plain(),
                menu_entry("x", Msg::A, |i| i.selected(true)),
                PAINT,
            ),
            row(
                "list.menu.on_select",
                plain(),
                menu_entry("x", Msg::B, |i| i),
                NONE,
            ),
            row(
                "list.menu.enabled",
                plain(),
                menu_entry("x", Msg::A, |i| i.enabled(false)),
                NONE,
            ),
            // Đổi loại hàng cùng khoá.
            row("list.menu.label", plain(), separator(), LAYOUT | PAINT),
            row(
                "list.menu.label",
                list_entry_el(item_entry("a")),
                separator(),
                LAYOUT | PAINT,
            ),
        ]
    }

    fn list_view(collapsed: bool) -> crate::widgets::list::ListView<Msg> {
        use crate::widgets::list::{ListSection, ListView};
        ListView::new(vec![
            ListSection::new(
                "s",
                vec![
                    ListItem::new("a", "A", Msg::A),
                    ListItem::new("b", "B", Msg::A),
                ],
            )
            .title("Nhóm")
            .collapsed(collapsed)
            .on_toggle(Msg::B),
        ])
    }

    /// Hàng của danh sách: mọi trường nhìn thấy được cho `PAINT` (không bao giờ `LAYOUT`: hàng cao cố định); thông điệp
    /// không cho bit nào.
    fn list_rows() -> Vec<Row> {
        let item = |f: fn(ListItem<Msg>) -> ListItem<Msg>| {
            list_entry_el(ListEntry::Item {
                item: f(ListItem::new("a", "Mục", Msg::A)),
                grouped: false,
            })
        };
        let header = |f: fn(ListHeader<Msg>) -> ListHeader<Msg>| {
            list_entry_el(ListEntry::Header(f(match header_entry() {
                ListEntry::Header(h) => h,
                _ => unreachable!(),
            })))
        };
        vec![
            row(
                "list.header.title",
                header(|h| h),
                header(|h| ListHeader {
                    title: "Khác".to_owned(),
                    ..h
                }),
                PAINT,
            ),
            row(
                "list.header.collapsed",
                header(|h| h),
                header(|h| ListHeader {
                    collapsed: true,
                    ..h
                }),
                PAINT,
            ),
            row(
                "list.header.on_toggle",
                header(|h| h),
                header(|h| ListHeader {
                    on_toggle: Some(Msg::B),
                    ..h
                }),
                NONE,
            ),
            row(
                "list.header.on_toggle",
                header(|h| h),
                header(|h| ListHeader {
                    on_toggle: None,
                    ..h
                }),
                NONE,
            ),
            row(
                "list.item.primary",
                item(|i| i),
                item(|i| ListItem {
                    primary: "Khác".to_owned(),
                    ..i
                }),
                PAINT,
            ),
            row(
                "list.item.secondary",
                item(|i| i),
                item(|i| i.secondary("phụ")),
                PAINT,
            ),
            row(
                "list.item.leading",
                item(|i| i),
                item(|i| i.leading(badge(Icon::StatusWorking, ColorRole::Success))),
                PAINT,
            ),
            row(
                "list.item.leading",
                item(|i| i.leading(badge(Icon::StatusWorking, ColorRole::Success))),
                item(|i| i.leading(badge(Icon::StatusError, ColorRole::Success))),
                PAINT,
            ),
            row(
                "list.item.trailing",
                item(|i| i),
                item(|i| i.trailing("3")),
                PAINT,
            ),
            row(
                "list.item.selected",
                item(|i| i),
                item(|i| i.selected(true)),
                PAINT,
            ),
            row(
                "list.item.on_select",
                item(|i| i),
                item(|i| ListItem {
                    on_select: Msg::B,
                    ..i
                }),
                NONE,
            ),
            row(
                "list.item.on_activate",
                item(|i| i),
                item(|i| i.on_activate(Msg::B)),
                NONE,
            ),
            row(
                "list.item.on_context_menu",
                item(|i| i),
                item(|i| i.on_context_menu(|_| Msg::B)),
                NONE,
            ),
            row(
                "list.item.grouped",
                list_entry_el(item_entry("a")),
                list_entry_el(ListEntry::Item {
                    item: ListItem::new("a", "Mục", Msg::A),
                    grouped: true,
                }),
                PAINT,
            ),
            row(
                "list.cells.cells",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(ListEntry::Cells(TableRow::new("a", ["x", "z"], Msg::A))),
                PAINT,
            ),
            row(
                "list.cells.selected",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(cells_entry(|r| r.selected(true))),
                PAINT,
            ),
            row(
                "list.cells.on_select",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(ListEntry::Cells(TableRow::new("a", ["x", "y"], Msg::B))),
                NONE,
            ),
            row(
                "list.cells.on_activate",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(cells_entry(|r| r.on_activate(Msg::B))),
                NONE,
            ),
            row(
                "list.cells.on_context_menu",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(cells_entry(|r| r.on_context_menu(|_| Msg::B))),
                NONE,
            ),
            row(
                "list.cells.slots",
                list_entry_el(cells_entry(|r| r)),
                list_entry_el(cells_entry(|r| r.widget(1, Element::label("w")))),
                PAINT,
            ),
            // Chỉ còn khác rỗng ở hàng chưa qua `widgets::list::entry`: widget trong cây là con của hàng, tự phân loại.
            row(
                "list.cells.widgets",
                list_entry_el(cells_entry(|r| r.widget(1, Element::label("v")))),
                list_entry_el(cells_entry(|r| r.widget(1, Element::label("w")))),
                NONE,
            ),
            // Đổi loại hàng cùng khoá.
            row(
                "list.cells.cells",
                list_entry_el(item_entry("a")),
                list_entry_el(cells_entry(|r| r)),
                PAINT,
            ),
        ]
    }

    /// Hai ô: ô đầu `size` dp với `min`, ô sau chia phần còn lại.
    fn split(axis: SplitAxis, size: f32, min: f32, live: bool) -> El {
        use crate::widgets::split::{Pane, SplitPane};
        let panes = vec![
            Pane::fixed(Element::label("a"), size).min(min),
            Pane::fill(Element::label("b"), 1.0),
        ];
        let split = match axis {
            SplitAxis::Row => SplitPane::row(panes, |_| Msg::A),
            SplitAxis::Column => SplitPane::column(panes, |_| Msg::A),
        };
        Element::split_pane(split.live(live))
    }

    fn split_rows() -> Vec<Row> {
        let base = || split(SplitAxis::Row, 100.0, 48.0, false);
        let bar = |axis| Element::new(ElementKind::Splitter(axis));
        vec![
            row(
                "kind.split_pane.axis",
                base(),
                split(SplitAxis::Column, 100.0, 48.0, false),
                LAYOUT,
            ),
            row(
                "kind.split_pane.panes",
                base(),
                split(SplitAxis::Row, 120.0, 48.0, false),
                LAYOUT,
            ),
            row(
                "kind.split_pane.panes",
                base(),
                split(SplitAxis::Row, 100.0, 60.0, false),
                LAYOUT,
            ),
            // `base()` tạo closure mới mỗi lần gọi.
            row("kind.split_pane.on_resize", base(), base(), NONE),
            row(
                "kind.split_pane.live",
                base(),
                split(SplitAxis::Row, 100.0, 48.0, true),
                NONE,
            ),
            row(
                "kind.splitter.axis",
                bar(SplitAxis::Row),
                bar(SplitAxis::Column),
                PAINT,
            ),
        ]
    }

    /// Hai nhóm cạnh nhau, ô đầu chiếm `ratio`, nhóm rộng ít nhất `min`.
    fn dock(ratio: f32, min: f32) -> El {
        use crate::widgets::dock::{Dock, DockSpec, DockTab, DockTree, SplitAxis};
        let group = |key: &str| {
            Box::new(DockSpec::Tabs {
                panels: vec![key.into()],
                active: 0,
            })
        };
        let spec = DockSpec::Split {
            axis: SplitAxis::Row,
            ratio,
            first: group("a"),
            second: group("b"),
        };
        let tree = DockTree::from_spec(spec).expect("bố cục");
        let tab = |_: &crate::id::Key| DockTab::new("x");
        let dock = Dock::new(&tree, tab, |_| Element::label("x"), |_| Msg::A);
        Element::dock(dock.min_group(Size::new(min, 100.0)))
    }

    fn dock_rows() -> Vec<Row> {
        let base = || dock(0.5, 120.0);
        vec![
            row("kind.dock.cells", base(), dock(0.6, 120.0), LAYOUT),
            row("kind.dock.min_group", base(), dock(0.5, 130.0), LAYOUT),
            // `base()` tạo closure mới mỗi lần gọi.
            row("kind.dock.on_action", base(), base(), NONE),
        ]
    }

    fn virtual_list_rows() -> Vec<Row> {
        let base = || virtual_list(|l| l);
        vec![
            row(
                "virtual_list.total",
                base(),
                virtual_rows(11, 28.0, |l| l),
                LAYOUT | PAINT,
            ),
            row(
                "virtual_list.row_height",
                base(),
                virtual_rows(10, 32.0, |l| l),
                LAYOUT | PAINT,
            ),
            // `base()` tạo hai closure mới mỗi lần gọi: cặp này khác địa chỉ ở cả `key_of` và `row`.
            row("virtual_list.key_of", base(), base(), NONE),
            row("virtual_list.row", base(), base(), NONE),
            row(
                "virtual_list.overscan",
                base(),
                virtual_list(|l| l.overscan(9)),
                NONE,
            ),
            row(
                "virtual_list.first_selected",
                base(),
                virtual_list(|l| l.first_selected(Some(3))),
                NONE,
            ),
            row(
                "virtual_list.index_of",
                base(),
                virtual_list(|l| l.index_of(|_| Some(0))),
                NONE,
            ),
        ]
    }

    #[test]
    fn classify_ignores_row_closures_and_marks_total_change_layout() {
        let base = || virtual_list(|l| l);
        assert_ne!(base(), base(), "closure mới: hai phần tử khác nhau");
        assert_eq!(classify(&base(), &base()), NONE);
        assert_eq!(
            classify(&base(), &virtual_rows(9, 28.0, |l| l)),
            LAYOUT | PAINT
        );
        // Hàng dựng thêm hay bớt là con thêm hay bớt: `STRUCTURE` trên danh sách.
        let filled = base().with_child(list_entry_el(item_entry("k0")).with_key("k0"));
        assert_eq!(classify(&base(), &filled), STRUCTURE);
    }

    #[test]
    fn a_list_row_never_asks_for_layout() {
        for r in list_rows() {
            assert!(
                !classify(&r.old, &r.new).intersects(LAYOUT),
                "hàng `{}` cao cố định nên không được cho LAYOUT",
                r.field
            );
        }
    }

    #[test]
    fn swapping_a_header_for_an_item_is_a_paint_only_change() {
        assert_eq!(
            classify(
                &list_entry_el(header_entry()),
                &list_entry_el(item_entry("h"))
            ),
            PAINT
        );
        assert_eq!(
            classify(
                &list_entry_el(item_entry("h")),
                &list_entry_el(header_entry())
            ),
            PAINT
        );
    }

    #[test]
    fn collapsing_a_section_is_structure_on_the_list_and_paint_on_its_header() {
        let open = Element::list(list_view(false));
        let shut = Element::list(list_view(true));
        // Các mục biến mất: danh sách cha nhận `STRUCTURE` (con thêm, bớt).
        assert!(classify(&open, &shut).contains(STRUCTURE));
        // Tiêu đề (con đầu, cùng khoá) đổi chevron: chỉ `PAINT`.
        assert_eq!(classify(&open.children()[0], &shut.children()[0]), PAINT);
    }

    fn checkbox(label: &str, state: CheckState, on_toggle: Msg) -> El {
        Element::checkbox(Checkbox::new(label, state, on_toggle))
    }

    fn checkbox_rows() -> Vec<Row> {
        let states = [
            CheckState::Unchecked,
            CheckState::Checked,
            CheckState::Mixed,
        ];
        let mut rows = vec![
            row(
                "kind.checkbox.label",
                checkbox("a", CheckState::Checked, Msg::A),
                checkbox("b", CheckState::Checked, Msg::A),
                LAYOUT | PAINT,
            ),
            // Giá trị `Msg` khác: không bit nào.
            row(
                "kind.checkbox.on_toggle",
                checkbox("a", CheckState::Checked, Msg::A),
                checkbox("a", CheckState::Checked, Msg::B),
                NONE,
            ),
        ];
        for old in states {
            for new in states {
                rows.push(row(
                    "kind.checkbox.state",
                    checkbox("a", old, Msg::A),
                    checkbox("a", new, Msg::A),
                    if old == new { NONE } else { PAINT },
                ));
            }
        }
        rows
    }

    fn switch(label: &str, on: bool, on_toggle: Msg) -> El {
        Element::switch(Switch::new(label, on, on_toggle))
    }

    fn switch_rows() -> Vec<Row> {
        let base = || switch("a", false, Msg::A);
        vec![
            row(
                "kind.switch.label",
                base(),
                switch("b", false, Msg::A),
                LAYOUT | PAINT,
            ),
            row("kind.switch.on", base(), switch("a", true, Msg::A), PAINT),
            row("kind.switch.on", base(), base(), NONE),
            row(
                "kind.switch.on_toggle",
                base(),
                switch("a", false, Msg::B),
                NONE,
            ),
        ]
    }

    fn progress(value: f32) -> El {
        Element::progress_bar(ProgressBar::new(value))
    }

    fn progress_rows() -> Vec<Row> {
        let field = "kind.progress_bar.value";
        vec![
            row(field, progress(0.5), progress(0.25), PAINT),
            row(field, progress(0.5), progress(0.5), NONE),
            // `NaN` đã thành 0 lúc dựng, nên không làm mỗi khung đều "khác".
            row(field, progress(f32::NAN), progress(f32::NAN), NONE),
            row(field, progress(f32::NAN), progress(0.0), NONE),
            row(field, progress(1.0), progress(7.0), NONE),
        ]
    }

    fn radio_group(labels: &[&str], selected: Option<usize>) -> El {
        Element::radio_group(RadioGroup::new(labels.iter().copied(), selected, |_| {
            Msg::A
        }))
    }

    fn radio(label: &str, selected: bool) -> El {
        Element::new(ElementKind::Radio(Radio {
            label: label.into(),
            selected,
        }))
    }

    fn radio_rows() -> Vec<Row> {
        let base = || radio_group(&["a", "b"], Some(0));
        vec![
            row(
                "kind.radio_group.count",
                base(),
                radio_group(&["a", "b", "c"], Some(0)),
                STRUCTURE,
            ),
            row(
                "kind.radio_group.selected",
                base(),
                radio_group(&["a", "b"], Some(1)),
                PAINT,
            ),
            row(
                "kind.radio_group.selected",
                base(),
                radio_group(&["a", "b"], None),
                PAINT,
            ),
            // Closure mới ở mỗi lần `view`: không bit nào.
            row("kind.radio_group.on_select", base(), base(), NONE),
            row(
                "kind.radio.label",
                radio("a", false),
                radio("b", false),
                LAYOUT | PAINT,
            ),
            row(
                "kind.radio.selected",
                radio("a", false),
                radio("a", true),
                PAINT,
            ),
        ]
    }

    fn slider(value: f64, with: impl Fn(Slider<Msg>) -> Slider<Msg>) -> El {
        Element::slider(with(Slider::new(value, |_| Msg::A)))
    }

    fn slider_rows() -> Vec<Row> {
        let base = || slider(0.5, |s| s);
        vec![
            row("kind.slider.value", base(), slider(0.6, |s| s), PAINT),
            // Cùng một giá trị sau khi kẹp: không bit nào.
            row(
                "kind.slider.value",
                slider(2.0, |s| s),
                slider(3.0, |s| s),
                NONE,
            ),
            row(
                "kind.slider.min",
                base(),
                slider(0.5, |s| s.range(-1.0, 1.0)),
                PAINT,
            ),
            row(
                "kind.slider.max",
                base(),
                slider(0.5, |s| s.range(0.0, 2.0)),
                PAINT,
            ),
            row(
                "kind.slider.step",
                base(),
                slider(0.5, |s| s.step(0.1)),
                NONE,
            ),
            // Closure mới ở mỗi lần `view`: không bit nào.
            row("kind.slider.on_change", base(), base(), NONE),
        ]
    }

    // Tay cầm texture không dựng được ngoài engine: đổi tay cầm ở `offscreen_changing_the_texture_handle_is_paint`.
    fn image_rows() -> Vec<Row> {
        let sized = |w, h| image_of(ImageSource::placeholder(w, h), |i| i);
        let dense = |d| image_of(ImageSource::placeholder(40, 20).density(d), |i| i);
        let base = || image(|i| i);
        let corner = |x| PixelRegion {
            x,
            y: 0,
            width: 8,
            height: 8,
        };
        vec![
            row("image.source", base(), sized(41, 20), LAYOUT | PAINT),
            row("image.source", base(), sized(40, 21), LAYOUT | PAINT),
            row("image.source", base(), dense(2.0), LAYOUT | PAINT),
            row(
                "image.source",
                base(),
                image_of(ImageSource::placeholder(40, 20).region(corner(0)), |i| i),
                LAYOUT | PAINT,
            ),
            row(
                "image.source",
                image_of(ImageSource::placeholder(40, 20).region(corner(0)), |i| i),
                image_of(ImageSource::placeholder(40, 20).region(corner(8)), |i| i),
                LAYOUT | PAINT,
            ),
            row("image.source", base(), base(), NONE),
            row(
                "image.sampling",
                base(),
                image(|i| i.sampling(ImageSampling::Nearest)),
                PAINT,
            ),
            row(
                "image.fit",
                base(),
                image(|i| i.fit(ImageFit::Cover)),
                PAINT,
            ),
            row("image.opacity", base(), image(|i| i.opacity(0.5)), PAINT),
        ]
    }

    /// Đổi tay cầm texture chỉ cho `PAINT`; cùng tay cầm thì không bit nào.
    #[test]
    fn offscreen_changing_the_texture_handle_is_paint() {
        use crate::engine::graphics::image::DecodedImage;
        use crate::engine::offscreen::{OffscreenConfig, OffscreenRenderer};
        let config = OffscreenConfig::new().with_prefer_software(true);
        let mut renderer = match OffscreenRenderer::new(config) {
            Ok(renderer) => renderer,
            Err(crate::engine::Error::NoAdapter(why))
                if std::env::var_os("MACON_REQUIRE_GPU").is_none() =>
            {
                eprintln!("SKIPPED: không có adapter GPU ({why})");
                return;
            }
            Err(e) => panic!("{e}"),
        };
        let pixels = DecodedImage::from_rgba8(1, 1, vec![255; 4]).expect("pixels");
        let mut create = || renderer.create_texture(&pixels).expect("texture");
        let (first, second) = (create(), create());
        let of = |texture| image_of(ImageSource::new(texture, 40, 20), |i| i);
        assert_eq!(classify(&of(first), &of(second)), PAINT);
        assert_eq!(classify(&of(first), &of(first)), NONE);
        assert_eq!(classify(&image(|i| i), &of(first)), PAINT);
    }

    fn all_rows() -> Vec<Row> {
        let mut rows = element_rows();
        rows.extend(kind_rows());
        rows.extend(tab_bar_rows());
        rows.extend(list_rows());
        rows.extend(virtual_list_rows());
        rows.extend(split_rows());
        rows.extend(checkbox_rows());
        rows.extend(switch_rows());
        rows.extend(progress_rows());
        rows.extend(radio_rows());
        rows.extend(slider_rows());
        rows.extend(image_rows());
        rows.extend(dock_rows());
        rows.extend(popup_rows());
        rows.extend(menu_rows());
        rows.extend(style_rows());
        rows.extend(layout_rows());
        rows.extend(interaction_rows());
        rows
    }

    #[test]
    fn every_row_of_the_table_classifies_as_expected() {
        for r in all_rows() {
            assert_eq!(
                classify(&r.old, &r.new),
                r.expect,
                "hàng `{}`: {:?} → {:?}",
                r.field,
                r.old,
                r.new
            );
        }
    }

    #[test]
    fn classification_is_symmetric() {
        for r in all_rows() {
            assert_eq!(
                classify(&r.new, &r.old),
                r.expect,
                "hàng `{}` đảo chiều",
                r.field
            );
        }
    }

    #[test]
    fn identical_elements_classify_as_none() {
        for r in all_rows() {
            assert_eq!(classify(&r.old, &r.old.clone()), NONE, "hàng `{}`", r.field);
            assert_eq!(classify(&r.new, &r.new.clone()), NONE, "hàng `{}`", r.field);
        }
        for s in samples() {
            assert_eq!(classify(&s, &s.clone()), NONE, "{}", s.tag());
        }
    }

    /// Lối tắt `unchanged_common` so với đường đầy đủ `classify_fields` (oracle): trên mọi hàng của bảng (hai chiều,
    /// và mỗi bên với bản sao của nó), mọi cặp biến thể và các ca `NaN`, lối tắt chỉ trả `true` khi đường đầy đủ trả
    /// `NONE`, và `classify` luôn bằng đường đầy đủ. Bảng có một hàng cho mỗi trường (`table_covers_every_field`), nên
    /// lối tắt bỏ sót một trường mà nó phải so (chữ, `on_press`, khoá con, padding, layout, kiểu dáng) thì đỏ ở đây.
    #[test]
    fn the_shortcut_agrees_with_the_full_classification() {
        let check = |old: &El, new: &El, what: &str| {
            let full = classify_fields(old, new);
            if unchanged_common(old, new) {
                assert_eq!(full, NONE, "lối tắt nhận {what} là không đổi");
            }
            assert_eq!(classify(old, new), full, "{what}");
        };
        let mut pairs = Vec::new();
        for r in all_rows() {
            pairs.push((r.old.clone(), r.new.clone(), r.field));
            pairs.push((r.new.clone(), r.old.clone(), r.field));
            pairs.push((r.old.clone(), r.old, r.field));
            pairs.push((r.new.clone(), r.new, r.field));
        }
        for a in samples() {
            for b in samples() {
                pairs.push((a.clone(), b, "biến thể"));
            }
        }
        pairs.push((
            El::column(vec![]).gap(f32::NAN),
            El::column(vec![]).gap(f32::NAN),
            "NaN layout",
        ));
        pairs.push((
            El::label("x").radius(f32::NAN),
            El::label("x").radius(f32::NAN),
            "NaN kiểu dáng",
        ));
        let mut taken = 0;
        for (old, new, what) in &pairs {
            check(old, new, what);
            taken += usize::from(unchanged_common(old, new));
        }
        assert!(taken > 0, "lối tắt không được dùng lần nào");
        // Lối tắt được dùng cho cặp không đổi của đúng chín loại nó nhận (nếu không, `classify` đúng nhưng mất lợi).
        let common = [
            "label",
            "button",
            "panel",
            "row",
            "column",
            "stack",
            "scroll_view",
            "scroll_row",
            "list",
        ];
        for s in samples() {
            assert_eq!(
                unchanged_common(&s, &s.clone()),
                common.contains(&s.tag()),
                "{}",
                s.tag()
            );
        }
    }

    #[test]
    fn composite_has_no_producer() {
        for r in all_rows() {
            assert!(!r.expect.intersects(Invalidation::COMPOSITE), "{}", r.field);
            assert!(!classify(&r.old, &r.new).intersects(Invalidation::COMPOSITE));
        }
    }

    #[test]
    fn changing_the_kind_of_any_variant_is_structure_only() {
        let all = samples();
        assert_eq!(all.len(), 28, "mỗi biến thể ElementKind một mẫu");
        for (i, a) in all.iter().enumerate() {
            for (j, b) in all.iter().enumerate() {
                let expect = if i == j { NONE } else { STRUCTURE };
                assert_eq!(classify(a, b), expect, "{} → {}", a.tag(), b.tag());
            }
        }
    }

    #[test]
    fn independent_changes_combine_with_union() {
        let old = El::label("a");
        let new = El::label("a")
            .width(Length::Fixed(5.0))
            .color(ColorRole::Primary);
        assert_eq!(classify(&old, &new), LAYOUT | PAINT);
        let old = El::column(vec![Element::label("a").with_key("a")]);
        let new = El::column(vec![
            Element::label("a").with_key("a"),
            Element::label("b").with_key("b"),
        ])
        .gap(3.0)
        .surface(SurfaceRole::Primary);
        assert_eq!(classify(&old, &new), STRUCTURE | LAYOUT | PAINT);
    }

    #[test]
    fn nan_is_never_reported_as_unchanged() {
        // `NaN != NaN`: dư bit (an toàn), không bao giờ thiếu bit.
        let nan = || El::column(vec![]).gap(f32::NAN);
        assert_eq!(classify(&nan(), &nan()), LAYOUT);
        let nan = || El::label("x").radius(f32::NAN);
        assert_eq!(classify(&nan(), &nan()), PAINT);
    }

    #[test]
    fn classify_does_not_look_into_children_or_compare_child_messages() {
        let mk = |msg| El::column(vec![Element::button("a", msg)]);
        assert_eq!(classify(&mk(Msg::A), &mk(Msg::B)), NONE);
    }

    // -----------------------------------------------------------------------------------------
    // `classify_state`
    // -----------------------------------------------------------------------------------------

    /// `WidgetState` dựng bằng literal đủ trường nên thêm trường mới là lỗi biên dịch ở đây.
    fn st(scroll_offset: f32, hovered: bool, pressed: bool, focused: bool) -> WidgetState {
        WidgetState {
            scroll_offset,
            hovered,
            pressed,
            focused,
            hover_part: None,
            edit: None,
            text_scroll_x: 0.0,
            active_item: None,
            text_scroll_y: 0.0,
            area_caret: crate::widgets::text_area::AreaCaret::default(),
            split_sizes: None,
            drop_preview: None,
        }
    }

    /// `split_pane` đang giữ cỡ tạm.
    fn on_split(sizes: [f32; 2]) -> WidgetState {
        WidgetState {
            split_sizes: Some(sizes.into()),
            ..st(0.0, false, false, false)
        }
    }

    /// Ô nhập đang focus với state soạn thảo `edit` và độ lệch cuộn ngang `x`.
    fn editing(edit: Option<crate::text_edit::TextEditState>, x: f32) -> WidgetState {
        WidgetState {
            edit,
            text_scroll_x: x,
            ..st(0.0, false, false, true)
        }
    }

    /// Thanh tab đang hover, con trỏ ở tab `part` (hoặc ở chỗ không phải tab nếu `None`).
    fn on_tab(part: Option<usize>) -> WidgetState {
        WidgetState {
            hover_part: part,
            ..st(0.0, true, false, false)
        }
    }

    /// Danh sách có hàng hoạt động `key`.
    fn on_item(key: Option<&str>) -> WidgetState {
        WidgetState {
            active_item: key.map(crate::id::Key::new),
            ..st(0.0, false, false, false)
        }
    }

    fn state_rows() -> Vec<(&'static str, WidgetState, WidgetState, Invalidation)> {
        let base = || st(0.0, false, false, false);
        vec![
            (
                "state.scroll_offset",
                base(),
                st(12.0, false, false, false),
                LAYOUT | PAINT,
            ),
            (
                "state.scroll_offset",
                st(12.0, false, false, false),
                base(),
                LAYOUT | PAINT,
            ),
            ("state.hovered", base(), st(0.0, true, false, false), PAINT),
            ("state.hovered", st(0.0, true, false, false), base(), PAINT),
            ("state.pressed", base(), st(0.0, false, true, false), PAINT),
            ("state.pressed", st(0.0, false, true, false), base(), PAINT),
            (
                "state.hovered",
                st(0.0, true, false, false),
                st(0.0, true, true, false),
                PAINT,
            ),
            // Focus chỉ đổi vòng focus (vẽ), không đổi hình học.
            ("state.focused", base(), st(0.0, false, false, true), PAINT),
            ("state.focused", st(0.0, false, false, true), base(), PAINT),
            // Focus cùng hover/press đổi trong một lần: vẫn chỉ `PAINT`.
            (
                "state.focused",
                st(0.0, true, true, false),
                st(0.0, false, false, true),
                PAINT,
            ),
            // Focus cùng cuộn: hợp hai bit.
            (
                "state.focused",
                base(),
                st(3.0, false, false, true),
                LAYOUT | PAINT,
            ),
            (
                "state.scroll_offset",
                st(f32::NAN, false, false, false),
                st(f32::NAN, false, false, false),
                LAYOUT | PAINT,
            ),
            // Tab dưới con trỏ đổi (cùng một thanh đang hover): chỉ vẽ lại.
            ("state.hover_part", on_tab(None), on_tab(Some(0)), PAINT),
            ("state.hover_part", on_tab(Some(0)), on_tab(Some(1)), PAINT),
            // Rời thanh: `hovered` và `hover_part` cùng đổi, vẫn chỉ `PAINT`.
            ("state.hover_part", on_tab(Some(2)), base(), PAINT),
            // Hàng hoạt động của danh sách đổi: chỉ vẽ lại (vòng focus quanh hàng khác); không đổi hình học.
            ("state.active_item", base(), on_item(Some("a")), PAINT),
            (
                "state.active_item",
                on_item(Some("a")),
                on_item(Some("b")),
                PAINT,
            ),
            ("state.active_item", on_item(Some("a")), base(), PAINT),
            // Tab dưới con trỏ đổi do cuộn: hợp hai bit.
            (
                "state.hover_part",
                on_tab(Some(0)),
                WidgetState {
                    scroll_offset: 96.0,
                    ..on_tab(Some(1))
                },
                LAYOUT | PAINT,
            ),
            // Ô nhập văn bản: chữ, con trỏ, vùng chọn, preedit, cuộn ngang chỉ vẽ lại.
            (
                "state.edit",
                editing(None, 0.0),
                editing(Some(TextEditState::new("a")), 0.0),
                PAINT,
            ),
            (
                "state.edit",
                editing(Some(TextEditState::new("ab")), 0.0),
                editing(Some(moved(TextEditState::new("ab"))), 0.0),
                PAINT,
            ),
            (
                "state.text_scroll_x",
                editing(None, 0.0),
                editing(None, 12.5),
                PAINT,
            ),
            (
                "state.text_scroll_x",
                editing(None, f32::NAN),
                editing(None, f32::NAN),
                PAINT,
            ),
            // Ô nhiều dòng: cuộn dọc và trạng thái con trỏ chỉ vẽ lại.
            (
                "state.text_scroll_y",
                base(),
                WidgetState {
                    text_scroll_y: 35.0,
                    ..base()
                },
                PAINT,
            ),
            (
                "state.area_caret",
                base(),
                WidgetState {
                    area_caret: crate::widgets::text_area::AreaCaret::default()
                        .with_revealed_for_test(),
                    ..base()
                },
                PAINT,
            ),
            ("state.split_sizes", base(), on_split([1.0, 2.0]), LAYOUT),
            (
                "state.split_sizes",
                on_split([1.0, 2.0]),
                on_split([2.0, 1.0]),
                LAYOUT,
            ),
            (
                "state.drop_preview",
                base(),
                WidgetState {
                    drop_preview: Some(crate::engine::geometry::Rect::default()),
                    ..base()
                },
                PAINT,
            ),
        ]
    }

    /// `state` với con trỏ lùi một grapheme (chỉ con trỏ đổi, chuỗi giữ nguyên).
    fn moved(mut state: TextEditState) -> TextEditState {
        state.apply(crate::text_edit::EditCommand::Move {
            motion: crate::text_edit::Motion::Left,
            select: false,
        });
        state
    }

    #[test]
    fn every_widget_state_field_has_a_row_and_classifies_as_expected() {
        for (field, old, new, expect) in state_rows() {
            assert_eq!(classify_state(&old, &new), expect, "hàng `{field}`");
            assert_eq!(
                classify_state(&new, &old),
                expect,
                "hàng `{field}` đảo chiều"
            );
        }
        let s = WidgetState::default();
        assert_eq!(classify_state(&s, &s.clone()), NONE);
        assert_eq!(
            classify_state(&s, &st(1.0, true, false, false)),
            LAYOUT | PAINT
        );
        // Không trường nào của state đổi hình học ngoài cuộn: `focused` không bao giờ cho `LAYOUT`.
        assert!(!classify_state(&s, &st(0.0, false, false, true)).intersects(LAYOUT));
        assert!(!classify_state(&on_tab(None), &on_tab(Some(3))).intersects(LAYOUT));
        assert!(
            !classify_state(
                &editing(None, 0.0),
                &editing(Some(TextEditState::new("x")), 9.0)
            )
            .intersects(LAYOUT),
            "soạn thảo không bao giờ đổi hình học"
        );
    }

    // -----------------------------------------------------------------------------------------
    // Thay đổi toàn cục
    // -----------------------------------------------------------------------------------------

    /// Tên từng nguồn thay đổi toàn cục; `match` đầy đủ nên thêm biến thể `EnvChange` thì phải thêm vào đây.
    fn env_name(change: EnvChange) -> &'static str {
        match change {
            EnvChange::Theme => "env.theme",
            EnvChange::Viewport => "env.viewport",
            EnvChange::ScaleFactor => "env.scale_factor",
            EnvChange::TextGeneration => "env.text_generation",
        }
    }

    const ENV_ROWS: [(EnvChange, Invalidation); 4] = [
        (
            EnvChange::Theme,
            Invalidation::LAYOUT.union(Invalidation::PAINT),
        ),
        (EnvChange::Viewport, Invalidation::LAYOUT),
        (
            EnvChange::ScaleFactor,
            Invalidation::LAYOUT.union(Invalidation::PAINT),
        ),
        (
            EnvChange::TextGeneration,
            Invalidation::LAYOUT.union(Invalidation::PAINT),
        ),
    ];

    #[test]
    fn every_global_change_has_a_row_and_classifies_as_expected() {
        for (change, expect) in ENV_ROWS {
            assert_eq!(classify_env(change), expect, "{}", env_name(change));
            assert!(!classify_env(change).intersects(Invalidation::COMPOSITE));
        }
        // Mọi thay đổi toàn cục đều cần layout lại (ràng buộc, chữ hoặc snap đổi).
        for (change, _) in ENV_ROWS {
            assert!(classify_env(change).intersects(Invalidation::LAYOUT));
        }
    }

    // -----------------------------------------------------------------------------------------
    // Độ phủ: thêm thuộc tính mà quên phân loại thì test đỏ (hoặc không biên dịch)
    // -----------------------------------------------------------------------------------------

    #[test]
    fn table_covers_every_field() {
        let mut expected: BTreeSet<&str> = BTreeSet::new();
        expected.extend(ELEMENT_FIELDS);
        expected.extend(style_fields(&StyleProps::default()));
        expected.extend(layout_fields(&LayoutProps::default()));
        expected.extend(interaction_fields(&InteractionProps::default()));
        expected.extend(state_fields(&WidgetState::default()));
        expected.extend(tab_fields(&Tab::new("k", "l", Msg::A)));
        expected.extend(badge_fields(&StatusBadge::new(
            Icon::Close,
            ColorRole::Primary,
            "n",
        )));
        for s in samples() {
            expected.extend(kind_fields(s.kind()).iter().copied());
        }
        // Tiêu đề nhóm cùng tag `list_entry` với mục nên không nằm trong `samples()`.
        expected.extend(
            kind_fields(list_entry_el(header_entry()).kind())
                .iter()
                .copied(),
        );
        expected.extend(
            kind_fields(menu_entry("x", Msg::A, |i| i).kind())
                .iter()
                .copied(),
        );
        expected.extend(
            kind_fields(list_entry_el(cells_entry(|r| r)).kind())
                .iter()
                .copied(),
        );
        let mut covered: BTreeSet<&str> = all_rows().iter().map(|r| r.field).collect();
        covered.extend(state_rows().iter().map(|r| r.0));
        let missing: Vec<_> = expected.difference(&covered).collect();
        assert!(
            missing.is_empty(),
            "thuộc tính chưa có hàng test: {missing:?}"
        );
        let unknown: Vec<_> = covered.difference(&expected).collect();
        assert!(
            unknown.is_empty(),
            "hàng test không khớp thuộc tính nào: {unknown:?}"
        );
    }

    // -----------------------------------------------------------------------------------------
    // Bench nhỏ: chi phí phân loại (chỉ in, không assert thời gian)
    // -----------------------------------------------------------------------------------------

    /// Cây phẳng (`Stack` với `n - 1` lá) hoặc dạng hàng (`Column` các `Row` 3 lá), cỡ ~`n` widget.
    fn bench_tree(n: usize, rows: bool, edit: u8) -> El {
        let leaf = |i: usize| -> El {
            let e = if i.is_multiple_of(2) {
                // `edit == 1`: đổi chữ mọi nhãn (LAYOUT | PAINT).
                Element::label(if edit == 1 {
                    format!("đã đổi {i}")
                } else {
                    format!("mục {i}")
                })
            } else {
                Element::button(format!("Nút {i}"), Msg::A)
            };
            // `edit == 2`: đổi màu mọi lá (PAINT).
            if edit == 2 {
                e.color(ColorRole::Primary)
            } else {
                e
            }
        };
        if rows {
            let per_row = 3;
            let count = (n - 1) / (per_row + 1);
            El::column(
                (0..count)
                    .map(|r| {
                        El::row((0..per_row).map(|k| leaf(r * per_row + k)).collect()).gap(8.0)
                    })
                    .collect(),
            )
        } else {
            El::stack((0..n - 1).map(leaf).collect())
        }
    }

    /// Ghép cặp node theo id (cây giống hệt về cấu trúc nên ghép theo vị trí); không xuống dưới cặp `STRUCTURE`.
    fn pairs<'a>(old: &'a El, new: &'a El) -> Vec<(&'a El, &'a El)> {
        let mut out = Vec::new();
        let mut stack = vec![(old, new)];
        while let Some((o, n)) = stack.pop() {
            out.push((o, n));
            if !classify(o, n).contains(Invalidation::STRUCTURE) {
                stack.extend(o.children().iter().zip(n.children()));
            }
        }
        out
    }

    fn percentile(sorted: &[Duration], p: f64) -> Duration {
        let rank = (p * sorted.len() as f64).ceil() as usize;
        sorted[rank.clamp(1, sorted.len()) - 1]
    }

    fn ns(d: Duration) -> f64 {
        d.as_secs_f64() * 1.0e9
    }

    fn sample(iters: usize, mut f: impl FnMut()) -> Vec<Duration> {
        for _ in 0..20 {
            f();
        }
        let mut v: Vec<Duration> = (0..iters)
            .map(|_| {
                let t = Instant::now();
                f();
                t.elapsed()
            })
            .collect();
        v.sort_unstable();
        v
    }

    /// Chạy: `cargo test --release -p macon-ui --lib invalidation -- --ignored --nocapture`.
    ///
    /// Đo `classify` trên mọi cặp node (đã ghép sẵn, ngoài vòng đo); kịch bản `khong_doi` so thêm với `==` của cả cây
    /// (`derive(PartialEq)`),
    /// là phương án (B) bị loại ở QĐ-2 (so cả node nên không phân biệt layout/paint, và `==` của `Element`
    /// đệ quy vào con). Chỉ in số; không assert thời gian.
    #[test]
    #[ignore = "bench: chạy với --release --ignored --nocapture"]
    fn classify_cost_bench() {
        println!(
            "ENV\tos={} arch={} cpu_threads={} release={} size_of Invalidation={} Element={}",
            std::env::consts::OS,
            std::env::consts::ARCH,
            std::thread::available_parallelism().map_or(0, std::num::NonZero::get),
            !cfg!(debug_assertions),
            size_of::<Invalidation>(),
            size_of::<El>(),
        );
        println!(
            "COLUMNS\tRESULT hinh_dang n kich_ban phep so_cap p50_ns_moi_node p95_ns_moi_node p99_ns_moi_node so_mau bit"
        );
        for rows in [false, true] {
            for n in [100_usize, 1_000, 10_000] {
                let iters = if n >= 10_000 { 200 } else { 1_000 };
                let old = bench_tree(n, rows, 0);
                for (scenario, edit) in [("khong_doi", 0_u8), ("doi_chu", 1), ("doi_mau", 2)] {
                    let new = bench_tree(n, rows, edit);
                    let list = pairs(&old, &new);
                    let count = list.len();
                    let mut acc = Invalidation::NONE;
                    let classify_times = sample(iters, || {
                        let mut bits = Invalidation::NONE;
                        for (o, nw) in &list {
                            bits |= classify(std::hint::black_box(o), std::hint::black_box(nw));
                        }
                        acc = std::hint::black_box(bits);
                    });
                    let shape = if rows { "hang" } else { "phang" };
                    let mut results = vec![("classify", &classify_times, format!("{acc:?}"))];
                    // `==` dừng ở chỗ khác biệt đầu tiên nên chỉ so được công bằng khi không có gì đổi (phải đi
                    // hết cây); ở hai kịch bản còn lại nó thoát sớm và số đo vô nghĩa, nên không đo.
                    let mut equal = false;
                    let eq_times;
                    if edit == 0 {
                        eq_times = sample(iters, || {
                            equal = std::hint::black_box(&old) == std::hint::black_box(&new);
                        });
                        results.push(("partial_eq_ca_cay", &eq_times, format!("equal={equal}")));
                    }
                    for (op, v, bits) in results {
                        println!(
                            "RESULT\t{shape}\t{n}\t{scenario}\t{op}\t{count}\t{:.2}\t{:.2}\t{:.2}\t{}\t{bits}",
                            ns(percentile(v, 0.50)) / count as f64,
                            ns(percentile(v, 0.95)) / count as f64,
                            ns(percentile(v, 0.99)) / count as f64,
                            v.len(),
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn bench_trees_have_the_requested_shape_and_scenarios_classify_as_labelled() {
        // Kiểm xác định (không phụ thuộc máy) cho bench: hình dạng thật của cây, số cặp, và bit từng cặp.
        fn depth(e: &El) -> usize {
            1 + e.children().iter().map(depth).max().unwrap_or(0)
        }
        fn count(e: &El) -> usize {
            1 + e.children().iter().map(count).sum::<usize>()
        }
        // (rows, số node, độ sâu, số lá, số nhãn) với n = 100.
        // Phẳng: `Stack` + 99 lá (nhãn ở chỉ số chẵn: 50 nhãn, 49 nút).
        // Hàng: `Column` + 24 `Row` + 72 lá (36 nhãn, 36 nút); `(100 - 1) / 4 = 24` hàng.
        let cases = [(false, 100, 2, 99, 50), (true, 97, 3, 72, 36)];
        for (rows, nodes, tree_depth, leaves, labels) in cases {
            let (old, n0, n1, n2) = (
                bench_tree(100, rows, 0),
                bench_tree(100, rows, 0),
                bench_tree(100, rows, 1),
                bench_tree(100, rows, 2),
            );
            for t in [&old, &n0, &n1, &n2] {
                assert_eq!(count(t), nodes, "rows={rows}: số node");
                assert_eq!(depth(t), tree_depth, "rows={rows}: độ sâu");
            }
            let same = pairs(&old, &n0);
            let text = pairs(&old, &n1);
            let color = pairs(&old, &n2);
            for (name, set) in [("same", &same), ("text", &text), ("color", &color)] {
                assert_eq!(set.len(), nodes, "rows={rows}, {name}: số cặp");
            }
            let tally = |set: &[(&El, &El)], bits: Invalidation| {
                set.iter().filter(|(o, n)| classify(o, n) == bits).count()
            };
            // Không đổi: mọi cặp không bit.
            assert_eq!(tally(&same, Invalidation::NONE), nodes, "rows={rows}");
            // Đổi chữ: đúng các nhãn có `LAYOUT | PAINT`, mọi cặp còn lại (nút, hàng, gốc) không bit.
            assert_eq!(tally(&text, LAYOUT | PAINT), labels, "rows={rows}");
            assert_eq!(
                tally(&text, Invalidation::NONE),
                nodes - labels,
                "rows={rows}"
            );
            // Đổi màu: đúng các lá có `PAINT`, mọi cặp còn lại (hàng, gốc) không bit.
            assert_eq!(tally(&color, PAINT), leaves, "rows={rows}");
            assert_eq!(
                tally(&color, Invalidation::NONE),
                nodes - leaves,
                "rows={rows}"
            );
        }
    }
}
