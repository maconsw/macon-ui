//! Chuyển sự kiện input vào cây widget: hit-test, hover/press/click, pointer capture, focus, phím.
//!
//! Mô-đun là riêng tư của crate (`pub(crate)` theo quy tắc điểm nối): mỗi widget mới thêm đúng một nhánh
//! `match` ở [`behavior_of`] (và, nếu cần, ở [`handles_key`]/[`key_action`]), theo `crate::widgets`.
//! Quy ước:
//! - hit-test dùng layout của khung đã vẽ (đúng cái người dùng thấy): [`InputIndex`] được dựng ngay sau
//!   `layout` trong cùng một giao dịch dựng khung, nên chỉ mục và hình trên màn luôn khớp nhau;
//! - mọi `match` trên `Key`, `NamedKey`, `PlatformEvent` đều có nhánh `_`;
//! - không dựng `Modifiers { .. }` bằng literal.
//!
//! # Vòng focus
//!
//! Vòng focus chỉ vẽ khi focus đến từ bàn phím (#150). Hai dữ kiện ở `UiRuntime`: cách nhập gần nhất ([`note_input_method`]) và
//! `WidgetState::focus_visible` của widget đang focus.
//! - Focus đổi, bằng bất kỳ đường nào (Tab, nhấp, `UiCx::focus`, modal mở hay đóng): hiện khi cách nhập gần nhất là bàn phím.
//!   Chưa có input nào thì coi như bàn phím (#159): focus app đặt lúc khởi động có vòng tới lần nhấn nút con trỏ đầu tiên.
//! - Nhấn một nút con trỏ: tắt ngay, kể cả khi focus đứng yên. Rê và lăn thì không, trừ rê trên mục menu ([`hover_menu_item`]).
//! - Focus đứng yên mà bấm phím điều hướng ([`reveals_focus`]) hay phím mà widget dùng ([`key_action`]): bật. Gõ chữ, phím tắt,
//!   Esc, phím bổ trợ, và phím mà widget giữ cho mình rồi chuyển tiếp cho app thì không.
//! - Ô nhập văn bản, `ControlTokens::focus_ring_always` và `Element::focus_ring` do `crate::paint` xét khi vẽ.
//!
//! # Thứ tự xử lý phím
//!
//! Đích của mọi phím đang giữ, chữ đi kèm lần nhấn và yêu cầu focus đang chờ nằm trong **một** máy trạng thái,
//! [`Keyboard`] (bảng chuyển ở `//!` của `crate::keyboard`). Ở đây chỉ có cách tính đích của một lần nhấn.
//!
//! 1. **Lần nhấn** (không lặp) đi qua các bước sau, **dừng ở bước đầu tiên xử lý nó**; bước dừng cho ra đích
//!    ([`KeyDest`]) được ghi vào bảng đường phím, kể cả khi lần nhấn bị nuốt hay không ai nhận:
//!    1. [`Ui::on_key`](crate::runtime::Ui::on_key): phím tắt cấp app (ví dụ `Ctrl+Shift+P`). Chạy
//!       TRƯỚC widget đang focus, kể cả khi widget giữ mọi phím (trừ Esc bỏ lần kéo tab của `dock`: [`dock::escape`]). Trả `Handled` thì dừng (đích: app).
//!    2. Hợp phím thoát focus (mặc định `Ctrl+Shift+F6`, đổi bằng `UiApp::with_focus_escape`): chuyển
//!       focus sang widget focus được kế tiếp nằm ngoài cây con của widget hiện tại (không còn thì bỏ
//!       focus). Đây là lối thoát theo WCAG 2.1.2 khi một widget giữ Tab. Dừng (đích: điều hướng).
//!       Ngay sau đó, phím ContextMenu và Shift+F10 mở menu ngữ cảnh nếu widget đang focus hay tổ tiên của nó có đăng ký
//!       (mục "Menu ngữ cảnh"; đích: widget đang focus, nên lần lặp và lần nhả bị nuốt); không thì phím đi tiếp như mọi phím.
//!    3. Widget đang focus nhận phím nếu [`KeyCapture`](crate::components::KeyCapture) của nó giữ phím
//!       đó, hoặc phím đó **không** là phím điều hướng (Tab, Escape, mũi tên, Enter, PageUp/Down,
//!       Home/End). Widget có xử lý riêng thì dùng (nút: Space kích hoạt); phím nó không xử lý thì widget
//!       "app đóng vai" (không hành vi riêng nhưng focus được, xem [`forwards_unhandled`]) chuyển tiếp cho
//!       `Ui::on_platform_event` (đích: chuyển tiếp tới widget đó; app biết đích bằng `UiCx::event_target`),
//!       còn widget có hành vi riêng (nút) nuốt (phím chữ khi nút đang focus không tới app). Dừng.
//!    4. Tab / Shift+Tab (không kèm Ctrl/Alt/Logo) đi tới / lui theo thứ tự cây trong **phạm vi focus**,
//!       quay vòng, bỏ qua widget vô hiệu. Phạm vi là cả cây, hoặc cây con của modal trên cùng (hook
//!       [`focus_scope_root`]: nút `modal` đứng sau cùng theo thứ tự duyệt trước, xem `crate::widgets::modal`). Dừng
//!       (đích: điều hướng).
//!    5. Hành động mặc định của widget đang focus cho phím điều hướng còn lại: nút: Enter kích hoạt (nút của `Select`: cả ↓). Ô đánh dấu
//!       (`Checkbox`) và công tắc (`Switch`) chỉ dùng Space (bước 3), nên Enter đi tiếp và không tới ai.
//!    6. Esc không ai dùng (widget đang focus không giữ Esc, `Ui::on_key` không nhận) khi có modal: phát `on_dismiss` của
//!       modal trên cùng (nuốt kể cả khi modal không có `on_dismiss` hoặc bị vô hiệu, khi đó không phát gì, như nhấp
//!       lên scrim của modal vô hiệu; đích: modal).
//!       Phím không ai nhận thì bị bỏ (đích: không ai).
//! 2. **Lần lặp**: `Ui::on_key` vẫn thấy trước (trả `Handled` thì dừng). Sau đó lần lặp đi tới **đích đã
//!    ghi của lần nhấn** cùng phím vật lý, không xét focus lúc nó tới: chuyển tiếp tới đúng widget đã nhận
//!    lần nhấn; đích điều hướng thì điều hướng lại (giữ Tab đi tiếp vòng focus, kể cả khi đi qua một widget giữ Tab: lần lặp
//!    không phải lần nhấn mới); mọi đích khác (nút, app, không ai) và lần lặp không có lần nhấn thì bị nuốt.
//!    Lần lặp không kích hoạt lại nút. **Ngoại lệ duy nhất** (U7): đích widget là một `ScrollView` đã dùng lần nhấn (mũi
//!    tên lên/xuống, PageUp/PageDown, Home/End) thì lần lặp **cuộn tiếp** nó, nếu nó còn trong chỉ mục của khung đã chốt,
//!    trong phạm vi focus (modal mở phía trên nó thì đường phím bị quên, như đích chuyển tiếp: "Phạm vi modal" dưới
//!    đây), không vô hiệu, không có vùng rỗng và vẫn dùng phím đó (xem mục "Cuộn"); không thì lần lặp bị nuốt như ở nút.
//! 3. **Lần nhả** đi tới đích đã ghi của lần nhấn: chuyển tiếp khi và chỉ khi lần nhấn đã được chuyển tiếp, tới
//!    đúng widget đã nhận lần nhấn (dù focus đã đổi giữa chừng, kể cả sang nút hay sang terminal khác). Lần lặp
//!    và lần nhả được ghép với lần nhấn theo **phím vật lý** (`PlatformEvent::Key::physical`), nên `Shift+1`
//!    (`"!"`) rồi thả Shift rồi nhả `"1"` vẫn là một phím (chi tiết và giới hạn ở `crate::keyboard`). Widget
//!    đích bị xoá hoặc đặt lại khi chốt một khung thì phím đang giữ gắn với nó bị quên: lần nhả bị nuốt (app
//!    đã tự bỏ widget; widget mới trùng id cũng không nhận lần nhả của lần nhấn nó chưa từng thấy). Widget chỉ
//!    mất focus, bị vô hiệu hay bị cắt mà vẫn còn trong cây thì vẫn nhận lần nhả. Mất focus cửa sổ quên hết.
//!
//!    **Phạm vi modal** (bảng "Đường giao sự kiện × trạng thái modal" ở `changes/U-OVERLAY.md`): widget đích ra
//!    ngoài phạm vi focus khi đang giữ (modal mở phía trên nó) cũng bị quên khi chốt khung, vĩnh viễn cho lần nhấn
//!    đó: lần lặp, chữ đi kèm và lần nhả đều bị nuốt, kể cả sau khi modal đóng; không chuyển sang modal (widget của
//!    modal chưa thấy lần nhấn). Lúc giao, lần lặp, lần nhả và chữ còn kiểm lại đích bằng cùng vị từ
//!    [`key_target_in_scope`], tính từ chỉ mục của khung đã chốt. Giữ Tab thì lần lặp điều hướng trong phạm vi hiện
//!    tại. `Ui::on_key` (bước 1.1) vẫn thấy mọi lần nhấn và lặp: đó là cấp app, không phải widget.
//! 4. **`TextInput`** đi kèm lần nhấn (engine phát `Key` rồi ngay sau đó `TextInput`) đi theo đích của lần
//!    nhấn đó, không theo focus lúc nó tới (nút kích hoạt bằng Space mà `on_message` chuyển focus sang
//!    terminal thì dấu cách không được rơi vào terminal): chỉ đích chuyển tiếp nhận chữ, mọi đích khác bỏ chữ.
//!    Văn bản độc lập (IME chốt chữ, dán, hay chữ tới sau một sự kiện khác) và `Ime*` chỉ đến widget đang
//!    focus: widget "app đóng vai" chuyển tiếp, widget có hành vi riêng (nút) **nuốt** (không thì Space kích
//!    hoạt nút sẽ gõ thêm một dấu cách vào app), không có widget focus thì bỏ. Quy tắc phân biệt hai loại (phím
//!    nào có thể sinh chữ, khi nào hết hạn) ở `crate::keyboard`.
//! 5. **Focus đang chờ** (`UiCx::focus` cho widget **chưa có** trong cây; widget có trong cây mà không focus
//!    được thì bị từ chối ngay, không chờ) bị huỷ bởi mọi đường đổi focus khác: nhấn nút chính vào widget focus
//!    được, Tab/Shift+Tab (kể cả lặp), hợp phím thoát, `UiCx::{focus, focus_next, focus_prev, blur}`, mất
//!    focus cửa sổ; lần chốt khung kế tiếp áp dụng hoặc bỏ nó. Nhờ vậy focus không tự nhảy về widget của một
//!    yêu cầu cũ sau khi người dùng đã tự chọn.
//!
//! # Con trỏ
//!
//! - Hit-test theo thứ tự vẽ ngược (nút sau trong duyệt trước nằm trên), giao với `clip` của layout. Đích
//!   là nút bấm được gần nhất (chính nó hoặc tổ tiên): nút bấm, widget focus được, hoặc widget có
//!   `cursor_icon`. Chỉ nút bấm, canvas có bộ nhận và widget focus được là widget **tương tác** (đếm nhấp, `interactive_ids`,
//!   kiểm vùng bấm): nhãn chỉ có `cursor_icon` nhận hover, nhấn và hình con trỏ nhưng không đếm nhấp (nhấn
//!   vào nó cắt chuỗi nhấp) và không có trong `interactive_ids`. Nút vô hiệu vẫn chặn phần bên dưới nhưng
//!   không hover, không nhấn, không focus. Khi có phạm vi modal, chỉ nút trong phạm vi được xét, phần còn lại bị chặn; nhấn rồi nhả lên chính nút `modal`
//!   (scrim) phát `on_dismiss`, còn chỗ trống của nội dung modal không phải đích nào (`InputNode::block`).
//! - Hover vào/ra cập nhật `UiRuntime::hovered`; `set_cursor` chỉ gọi khi hình đổi. Khi hover không đổi
//!   thì không cấp phát. Đang capture (kéo), hover vẫn đi theo widget dưới con trỏ (nút đang kéo hiện nhấn
//!   khi con trỏ ở trong nó, nhả khi ra ngoài); hình con trỏ theo chủ capture.
//! - **Một hàm** `pointer_target(p)` (`Scrollbar` / `Widget` / `None`, theo thứ tự vẽ: thanh cuộn của `ScrollView` che
//!   widget bên dưới trong dải) dùng chung cho hover, hình con trỏ, nhấn, nhả, nút giữa và con lăn; bảng hành động ×
//!   vị trí × capture ở `changes/U7.md` (r5). Dưới thanh cuộn không hover, không click, không có vùng tab.
//! - Nhấn nút chính: nếu đích focus được thì nhận focus (đích không focus được, hoặc nhấn vào chỗ trống, thì
//!   không đổi focus), rồi `PointerCapture::begin`. Nhả trên đúng widget đó mà vẫn nằm trong nó là click.
//! - `click_count` dùng **hẹn giờ 500 ms** của UI (`Context` không có `now()`; hẹn nội bộ không tới app): nhấn
//!   lần nữa trên cùng widget khi hẹn còn thì đếm tiếp, quá hạn hoặc đổi widget thì về 1. Chuỗi là máy trạng thái
//!   `Idle` / `Pressed(đích, n)` / `Completed(đích, n, hẹn)` với **một** hàm chuyển (`click_step`, bảng ở `ClickChain`): lần nhấn
//!   chỉ ghi số đếm dự kiến (`Pressed`, không có hẹn giờ) và chuỗi chỉ **tăng** khi cú nhấp hoàn tất (nhả trong đúng đích đã
//!   nhấn, `release`; hàng danh sách, `CountOn::Complete`; canvas, nút và thanh tab giữ hợp đồng U-CANVAS và đếm ngay lúc nhấn, `CountOn::Press`); mọi cách huỷ lần nhấn (nhả ra ngoài, nhả không còn chủ, mất capture ở `settle_capture`, đích bị gỡ hay
//!   đặt lại, mất focus cửa sổ, nhấn thanh cuộn) đưa lần nhấn đang giữ (hoặc cả chuỗi) về `Idle`. "Cùng widget" là cùng
//!   **đời** (id và thế hệ): widget bị đặt lại khi chốt khung (đổi loại, hoặc tổ tiên đổi loại, kể cả khi nó giữ id và
//!   loại) là widget mới, chuỗi nhấp trên nó bị huỷ cùng hẹn giờ.
//! - Capture và dựng lại khung: khi chốt khung mà chủ capture bị vô hiệu, có vùng rỗng hoặc không còn
//!   trong chỉ mục thì capture bị huỷ và trạng thái nhấn của nó bị xoá (không thì nút bị vô hiệu hay cuộn khỏi
//!   vùng nhìn rồi bật lại/hiện lại cùng id vẫn phát thông điệp khi nhả nút chuột đã nhấn từ trước).
//! - Mất focus cửa sổ: huỷ capture, bỏ trạng thái nhấn và chuỗi nhấp. `PointerLeft` không huỷ capture; huỷ
//!   khi có lần nhấn mới mà capture còn (xem [`crate::capture`]).
//! - **Lần chạm bị huỷ** (ui#136): lần nhả nút chính sau `PointerLeft` mà chưa có `PointerMoved` huỷ thao tác đang giữ thay vì
//!   hoàn tất nó ([`cancel_release`], trước mọi widget): không cú nhấp, không thả tab, không áp vị trí nhả, chuỗi nhấp bị
//!   cắt. Slider và vạch chia giữ giá trị đã phát; cỡ chưa phát của vạch bị bỏ. Có `PointerMoved` sau `PointerLeft` thì lần
//!   nhả là lần nhả thường.
//! - Nút phụ (giữa, phải...): thanh tab là đích `pointer_target` nhận nút giữa trước (mục "Thanh tab"); thanh không
//!   nhận thì tới canvas có bộ nhận đang giữ capture hoặc là đích `pointer_target` (mục "Canvas"); không có canvas như
//!   thế thì nút phải tới menu ngữ cảnh (mục "Menu ngữ cảnh"), rồi mới chuyển tiếp cho app. Cuộn: xem mục "Cuộn", "Thanh tab" và "Canvas" dưới đây. `ModifiersChanged` luôn
//!   chuyển tiếp cho app (UI chỉ ghi lại phím bổ trợ cho sự kiện con trỏ của canvas).
//!
//! # Cuộn (U7)
//!
//! Hình học của khung đã vẽ (`rect`, `clip`, và `LayoutNode::scroll`) đã tính độ lệch cuộn, nên hit-test dùng thẳng
//! nó: nút cuộn khỏi vùng nhìn không trúng, nút ở vị trí đã cuộn trúng đúng chỗ nó hiện.
//!
//! - **Con lăn / touchpad** (`PlatformEvent::Scroll`): leo từ nút trên cùng dưới con trỏ lên các tổ tiên; widget
//!   trong cùng **còn cuộn được theo sự kiện đó** nhận nó: thanh tab (dải tab chưa chạm đầu mút theo hướng đó, mục
//!   "Thanh tab") hay `ScrollView` (độ lệch chưa chạm đầu/cuối); đã chạm thì chuyển ra tổ tiên ngoài hơn. Canvas có bộ
//!   nhận gặp trên đường leo (U-CANVAS) luôn nhận sự kiện (nó không báo được "đã chạm đầu mút"), nên canvas trong một
//!   `ScrollView` nhận con lăn trên nó thay vì `ScrollView` (mục "Canvas"). `Lines` nhân
//!   `typography.scroll_line_height`, `Points` là dp. `y` dương (quy ước winit) là xem về đầu nội dung. Không widget nào
//!   nhận (hoặc `ScrollView` mà chỉ có `x`) thì tới canvas có bộ nhận đang giữ capture, không có thì chuyển tiếp cho app
//!   như trước U7.
//! - **`ScrollRow`** (ui#96) theo mọi quy tắc ở mục này trên trục ngang: `x` của con lăn (hay Shift cùng `y`), thanh cuộn sát mép
//!   dưới, ←/→. Một sự kiện có cả `x` và `y` cuộn được một vùng ngang và một vùng dọc lồng nhau.
//! - **Thanh cuộn** (con trượt 6 dp sát mép phải, vẽ đè lên nội dung nên thắng mọi widget bên dưới nó, kể cả thanh tab
//!   nằm trong `ScrollView`: hit-test theo thứ tự vẽ ngược, xem `pointer_target`): nhấn nút
//!   chính trên con trượt bắt đầu kéo bằng pointer capture (chủ capture là `ScrollView`; vẫn kéo được khi con trỏ
//!   ra ngoài dải, kể cả ra ngoài cửa sổ); nhấn trên phần còn lại của dải thì con trượt nhảy về giữa con trỏ rồi kéo
//!   tiếp được. Lần kéo kết thúc khi nhả, mất focus cửa sổ (capture bị huỷ) hoặc có lần nhấn mới. Lần kéo dùng hình học
//!   (hành trình, `max_offset`) ghi lúc nhấn, không đọc lại từ khung sau; chỉ neo lại tại chỗ con trỏ khi dải hay
//!   `max_offset` đổi, hoặc khi một nguồn khác đã đổi độ lệch (xem `ScrollDrag`). `ScrollView` không có con trượt (không
//!   tràn, hay dải không còn một pixel hành trình, xem `ScrollInfo::thumb`) không có thanh cuộn nhận nhấn; có con trượt thì
//!   luôn kéo được (một định nghĩa duy nhất trên lưới pixel, `ScrollInfo::travel`).
//! - **Phím**, khi `ScrollView` đang focus (nó chỉ focus được nếu app đặt `.focusable(true)`): mũi tên lên/xuống một
//!   dòng, PageUp/PageDown một vùng nhìn trừ một dòng, Home/End về đầu/cuối (không kèm Ctrl/Alt/Logo; lần lặp khi giữ
//!   phím cuộn tiếp). Phím khác tới `ScrollView` bị nuốt như ở nút. Mọi phím trên chạy ở bước 1.5 (phím điều hướng
//!   mặc định) hoặc 1.3 nếu `KeyCapture` của nó giữ.
//! - **Focus vào tầm nhìn:** widget vừa nhận focus bằng Tab/Shift+Tab, hợp phím thoát focus, `UiCx::focus*`, yêu
//!   cầu focus đang chờ, hoặc do modal đặt (widget ban đầu khi modal mở, đích trả về khi modal đóng: [`settle_overlays`],
//!   `ScrollIntent::ModalFocus`) được xin cuộn vào tầm nhìn trong mọi `ScrollView` tổ tiên (cuộn ít nhất có thể, để **cả
//!   vòng focus** nằm trong clip); nhấp chuột thì không (cuộn giữa lúc nhấn và nhả làm dời nút khỏi dưới con trỏ).
//! - **Modal (U-OVERLAY):** mọi đường trên chỉ thấy phạm vi modal: `pointer_target` (hover, nhấn, nhả, nút giữa, con lăn)
//!   tìm nút trên cùng và leo tổ tiên **trong** phạm vi, nên `ScrollView` nền và thanh cuộn của nó nằm dưới modal không
//!   nhận gì; phím cuộn đang giữ trên `ScrollView` nền bị quên khi modal mở ([`key_target_in_scope`]).
//! - **Popup (U-POPUP):** `popup` là [`Behavior::Modal`], nên mọi chỗ ghi "modal" trong tài liệu này áp cho cả hai.
//! - **Phân xử:** mọi nguồn trên (con lăn, phím, nhấn/kéo thanh cuộn, focus đổi, `blur`, `scroll_into_view`) báo một
//!   `ScrollIntent` trước khi đổi độ lệch; một hàm duy nhất quyết định yêu cầu cuộn đang chờ còn sống hay không (bảng ở
//!   `crate::widgets::scroll`): thao tác trực tiếp huỷ mọi yêu cầu đang chờ, giữa các yêu cầu tự động thì lời gọi sau
//!   cùng thắng, chuột đổi focus và `blur` chỉ huỷ yêu cầu do focus.
//! - Mọi thay đổi cuộn chỉ xin một khung **layout lại** (không dựng lại `view`): `UiRuntime::needs_relayout`.
//!
//! # Canvas
//!
//! Canvas (`crate::widgets::canvas`) nhận sự kiện qua bộ nhận `Canvas::on_event`, ở toạ độ cục bộ, **không** qua
//! `Ui::on_platform_event`. Đích được chọn bằng đúng các quy tắc trên; canvas chỉ thêm cách giao:
//! - Canvas có bộ nhận (hoặc hình con trỏ riêng) là đích của con trỏ; focus được theo `Canvas::focusable` (mặc
//!   định: có bộ nhận), phím giữ là hợp của `Canvas::key_capture` và `Element::key_capture`, hình con trỏ là
//!   `Canvas::cursor` trừ khi phần tử có `cursor_icon`.
//! - `PointerMoved` tới chủ capture nếu nó là canvas (kéo ra ngoài vẫn nhận), không thì tới canvas đang hover;
//!   nút chính tới canvas giữ capture (nhấn: sau khi focus và capture đã đặt; nhả: kể cả ngoài canvas). Nút phụ
//!   tới canvas có bộ nhận đang giữ capture hoặc là đích `pointer_target` (không thì chuyển tiếp cho app như
//!   trước; nút phải trên canvas có `on_context_menu` riêng thì mở menu, mục "Menu ngữ cảnh"); `Scroll` theo
//!   đường leo của mục "Cuộn": canvas có bộ nhận gặp trên đường leo, hoặc (không widget nào nhận)
//!   canvas có bộ nhận đang giữ capture; lúc giao, chủ capture là canvas có bộ nhận thì nó thắng. Canvas có bộ nhận là
//!   widget tương tác (kể cả `focusable(false)`): đếm nhấp (`click_count` của
//!   `CanvasEvent::PointerButton`; nút phụ luôn là 1) và có trong `interactive_ids`; canvas chỉ có hình con trỏ thì
//!   không, như nhãn chỉ có `cursor_icon`.
//! - Canvas trong `ScrollView` (U7): mọi quyết định con trỏ dùng `pointer_target`, nên trên dải thanh cuộn (khi có con
//!   trượt) canvas bên dưới **không** là đích: không hover (rê vào dải là `PointerLeft` cho canvas), không nhận nhấn
//!   (nút chính ở đó bắt đầu kéo thanh cuộn), không nhận nút phụ hay con lăn. Hit-test giao `clip` của `ScrollView`
//!   (phần đã cuộn khỏi vùng nhìn không trúng) và toạ độ cục bộ tính từ `rect` của khung đã vẽ, tức đã trừ độ lệch
//!   cuộn. Lần nhả của lần nhấn canvas vẫn tới nó dù nhả trên dải thanh cuộn (nó vẫn giữ capture), nhưng không phải
//!   click.
//! - Lần chạm bị huỷ (mục "Con trỏ"): canvas đang giữ capture nhận `CaptureLost`, **không** nhận lần nhả.
//! - Phím, `TextInput` và `Ime*` mà các bước ở trên **chuyển tiếp** tới một canvas được giao cho bộ nhận của nó
//!   thay vì cho app ([`take_canvas_input`]). Canvas không có bộ nhận nuốt chúng.
//! - **Một cổng giao.** Các bước ở đây chỉ chọn đích và đổi trạng thái; chúng **không bao giờ** gọi bộ nhận. Sự kiện
//!   đầu vào của canvas được ghi thành [`CanvasInput`] (cách tìm đích) và giao ở cổng `UiApp::deliver_input`: (a) giao
//!   mọi chuyển trạng thái đang chờ, **từng cái**, mỗi cái rồi `on_message` của nó ngay, tới khi ổn định
//!   ([`next_transition`]); (b) tính lại đích theo trạng thái lúc đó; (c) gọi bộ nhận ([`deliver_input`]). Chỗ duy nhất
//!   gọi bộ nhận là `call_receiver`, chỉ hai hàm trên dẫn tới nó.
//! - **Modal (U-OVERLAY).** Ở bước (b), đích nằm ngoài phạm vi modal hiện tại bị bỏ, cho mọi loại đầu vào
//!   ([`canvas_in_scope`]): canvas dưới modal trên cùng không nhận gì, canvas trong modal nhận bình thường. Khi modal mở,
//!   lần chốt khung bỏ focus, hover và capture của canvas nền nên nó nhận `CaptureLost`, `PointerLeft`, `FocusLost` (thông
//!   báo mất trạng thái không qua vị từ phạm vi); khi modal đóng, focus trả về (`settle_overlays`) tới đời hiện tại của
//!   canvas qua `FocusGained`. Bảng ở `changes/U-OVERLAY.md`.
//! - Mọi trạng thái theo canvas (đã báo, chuỗi nhấp, cỡ, vùng IME, bộ nhớ đệm) nằm ở `CanvasLife` trong runtime và
//!   được khoá theo **đời** (id và thế hệ do `reconcile` cấp). Đời của id bị gỡ hoặc đặt lại kết thúc ngay ở
//!   `reconcile` (`CanvasLife::retire`), kể cả khi khung mới có canvas cùng id và cùng loại (tổ tiên đổi loại).
//! - Chuyển trạng thái (`CaptureLost`, `PointerLeft`, `FocusLost`, `FocusGained`) do [`next_transition`] phát, mỗi lần
//!   gọi một cái: nó so focus, hover và chủ capture hiện tại (theo đời) với lần báo trước nên mỗi lần đổi chỉ phát một
//!   lần, dù đổi ở đâu, và giao sự kiện mất trạng thái của đời đã kết thúc cho bộ nhận **của đời đó** (khung trước),
//!   không bao giờ cho canvas mới cùng id. Người dùng tự nhả nút chuột không phải `CaptureLost`. Hết việc thì vùng IME
//!   của canvas đang focus được báo cho host khi đổi.
//! - **Ghi sau khi giao**: trạng thái "đã báo" (focus/hover/capture, cỡ, vùng IME) chỉ được ghi khi đã tới nơi nhận.
//!   Canvas focus được nhưng chưa có `on_event` không được ghi là đã nhận `FocusGained` hay `Resized`; khi app gắn bộ
//!   nhận (cùng đời), lần đồng bộ đầu tiên phát `FocusGained` (nếu đang focus) và lần chốt khung phát `Resized` của
//!   cỡ hiện tại, trước mọi phím.
//! - Thứ tự: `UiApp` đồng bộ chuyển trạng thái trước và sau mỗi sự kiện, ở cổng trước mỗi sự kiện đầu vào của canvas
//!   (con trỏ, phím, chữ, IME, `WindowFocus`), sau `on_key` **trước khi chọn đích** của phím, sau khi vẽ một khung, và
//!   **sau mỗi `on_message`** (không phải sau cả lô): đổi do `on_message` gây ra (`UiCx::focus` khi nhận `FocusGained`)
//!   được báo ngay, và `on_message` của các chuyển trạng thái đó chạy trước thông điệp kế và trước khi bộ nhận được gọi
//!   cho sự kiện hiện tại; lồng có giới hạn tầng (`UiError::SettleLimit`). Phím, chữ, IME, con trỏ tới đích tính lúc
//!   giao. Lần nhấn phím, văn bản độc lập và `Ime*` chỉ giao cho canvas mà đời hiện tại đã nhận `FocusGained`
//!   ([`ready_for_keys`]). Bảng thứ tự đầy đủ ở `changes/U-CANVAS.md`.
//! - `FocusChanged`: `CaptureLost` cho canvas vừa mất capture (bước settle của cổng), rồi `WindowFocus` cho canvas đang
//!   focus ([`CanvasInput::WindowFocus`]). Sau mỗi khung dựng lại hay layout lại đã được vẽ: `Resized` khi cỡ do layout cấp đổi so với
//!   cỡ đã giao cho bộ nhận của đời đó ([`PendingSizes`], trong [`next_transition`]), rồi chuyển trạng thái do chốt khung.
//!
//! # Thanh tab (`TabBar`)
//!
//! Thanh là **một** widget; các tab là vùng con. Logic là các hàm thuần của `TabBar` (`key`, `wheel`, `respond`); ở
//! đây chỉ ghép. Mọi quyết định của con trỏ trên thanh đọc **khung đã vẽ** (`TabFrame`, xem `widgets::tabs`): vùng bấm
//! đã cắt theo dải tab và clip hiệu lực, khoá tab, cờ "nút đóng đã vẽ", nút cuộn đã vẽ, tab hover và tab chọn của lần
//! vẽ cuối. `UiApp` thay khung này **chỉ khi vẽ** một khung mới; không có đường tính thứ hai từ state (hover, độ lệch)
//! có thể đã đi trước hình trên màn hình (Codex tabs-r1 #1, tabs-r2 #3, tabs-r3 #1, #2).
//! - Thanh focus được mặc định, đích con trỏ, hình con trỏ `Pointer`. Vô hiệu (`.disabled(true)`) thì như mọi
//!   widget vô hiệu: không hover, không nhấn, không focus, không cuộn, nút giữa và cuộn đi tiếp cho app.
//! - Hover: `PointerMoved` chỉ xin khung khi tab dưới con trỏ khác tab hover của khung đã vẽ ([`sync_pointer`]); tab
//!   hover (`WidgetState::hover_part`) được ghi một lần mỗi khung, ngay trước khi vẽ ([`commit_hover`]).
//! - Nhấn và nhả theo máy trạng thái [`TabPresses`] (một ô mỗi nút: `Idle`, `Armed { thanh, đích }`, `Cancelled`).
//!   Lần nhấn ghi **đích** từ khung đã vẽ: loại vùng (thân tab, nút đóng đã vẽ, ◂, ▸) và **khoá** tab. Lần nhả là cú
//!   nhấp khi và chỉ khi lần nhấn còn `Armed` và khung đã vẽ lúc nhả còn vùng cùng loại, cùng khoá, chứa điểm nhả:
//!   chọn (`on_select`), đóng (`on_close`), hoặc cuộn một tab từ độ lệch hiện hành (◂ ▸). Nhấn vào thanh cũng lấy focus
//!   như mọi widget focus được.
//! - Nút giữa: nhấn trên thân một tab đóng được (của khung đã vẽ) thì thanh nhận lần nhấn; nhả trên tab **cùng khoá**
//!   thì phát `on_close`. Lần nhấn thanh đã nhận (kể cả đã bị huỷ) thì lần nhả không tới app; nhấn ở chỗ khác (tab không
//!   đóng được, nút cuộn, ngoài thanh) thì cả hai lần chuyển tiếp như cũ.
//! - Huỷ (chỗ duy nhất: `TabPresses::cancel`): khung mới được vẽ mà vùng của đích biến mất (trừ tab của `dock` đang được
//!   kéo, chỉ cuộn khuất), thanh bị gỡ, reset, vô
//!   hiệu, có vùng rỗng hay ra ngoài phạm vi modal, nút chính mất capture ([`frame_committed`]); mất focus cửa sổ
//!   ([`window_focus_lost`]); nhấn nút khác. Lần nhả của lần nhấn đã huỷ không kích hoạt và không tới app (bảng ở
//!   `changes/U-TABS.md`; phạm vi modal: bảng "Đường giao sự kiện × trạng thái modal" ở `changes/U-OVERLAY.md`).
//! - Cuộn: con lăn trên thanh tràn cuộn dải tab (`TabBar::wheel`, hình học của khung đã vẽ, độ lệch của state) và không
//!   tới app; thanh không cuộn được (không tràn, hay đã ở đầu mút theo hướng đó) thì sự kiện đi tiếp lên `ScrollView` tổ
//!   tiên (mục "Cuộn"), không ai nhận thì cho app. Cuộn dải tab không phải nguồn của bộ phân xử cuộn (không đổi
//!   `ScrollView` nào nên không huỷ yêu cầu cuộn đang chờ). Như mọi đường con trỏ của thanh, đích lấy từ
//!   `pointer_target` (giới hạn theo phạm vi modal): thanh nằm dưới modal không cuộn, không hover, không nhận nút giữa.
//! - Trong `ScrollView`: rect và clip của thanh là của khung đã cuộn, nên khung đã vẽ (`TabFrame`) cắt tab, nút đóng
//!   và nút cuộn theo clip của `ScrollView`: phần đã cuộn khỏi vùng nhìn không nhận nhấp. Thanh cuộn của `ScrollView`
//!   vẽ sau thanh tab (thứ tự vẽ ngược): trên dải của nó (khi có con trượt) không tab nào nhận hover, nhấn, nhả, nút giữa
//!   hay con lăn (`tab_point`); nút chính ở đó là của thanh cuộn, nút giữa đi tiếp cho app, con lăn đi thẳng lên
//!   `ScrollView`. `ScrollView` cuộn giữa lúc nhấn và nhả không huỷ lần nhấn: khung mới
//!   vẽ còn vùng của đích thì lần nhả trên vùng đó (ở chỗ mới của nó) vẫn là cú nhấp; vùng đã bị cắt hết thì huỷ
//!   ([`frame_committed`]).
//! - Bàn phím (thanh đang focus): ←/→, Home/End, Enter (phím điều hướng: bước 1.5) và Space, Delete (bước 1.3) theo
//!   `TabBar::key`; phím khác bị thanh nuốt như với nút. Lần lặp của phím đã được thanh xử lý bị nuốt (không chọn
//!   tiếp khi giữ phím mũi tên). Phím không phụ thuộc hình học hay hover: `TabBar` của chỉ mục là cây của chính khung đã
//!   vẽ (chỉ mục và khung được thay trong cùng một `RedrawRequested`).
//! - Tab chọn nằm trong dải đã vẽ: khi dựng khung, [`settle_tabs`] đưa tab chọn vào dải (`TabStrip::reveal`) trừ khi
//!   độ lệch hiện tại là lựa chọn của người dùng (chi tiết ở hàm).
//!
//! # Ô nhập văn bản (`TextInput`, U8b)
//!
//! Ô là widget focus được, đích con trỏ (hình `Text`), giữ mũi tên và Home/End (Enter khi có `on_submit`, Esc khi có
//! `on_cancel`). Nó **không** có cách xử lý phím riêng ở bước định tuyến ([`handles_key`] là `false`): mọi phím nó nhận
//! theo các bước trên (1.3, lần lặp, lần nhả), chữ đi kèm lần nhấn (bước 4), văn bản độc lập và `Ime*` được **chuyển
//! tiếp** tới nó như tới canvas, rồi [`take_canvas_input`] đổi thành sự kiện chờ giao, nên chúng không bao giờ tới
//! `Ui::on_platform_event`. Nhấn nút chính lên ô (sau khi focus và capture đã đặt) và rê khi ô giữ capture cũng thành sự
//! kiện chờ giao (`PointerTo::Captor`, `PointerTo::Hover`); lần rê chỉ kéo chọn khi lần nhấn đang giữ đã đặt được con
//! trỏ (`InputState::text_drag`). Cổng `UiApp::deliver_input` tính lại đích lúc giao bằng
//! [`text_input_event`]: cùng vị từ phạm vi modal với canvas ([`canvas_in_scope`]), đích độc lập phải còn đang focus, ô không
//! vô hiệu và có vùng; rồi `widgets::text_input::respond` áp lệnh soạn thảo. Chỉ một đường: không có chỗ nào khác sửa state
//! soạn thảo theo sự kiện. Lần nhả phím tới ô bị nuốt. Clipboard (U-CLIPBOARD) không thêm đường: trong sự kiện phím,
//! `UiApp` ghi (cắt, chép) và xin đọc (dán, đọc xác nhận của cắt) trên host, và nhớ **đời** của ô cho đúng sự kiện đó. Câu
//! trả lời (`ClipboardText`) phải là sự kiện **ngay sau** sự kiện phím; tới sau một sự kiện khác thì bị bỏ. Câu đúng hạn
//! qua cổng lúc giao (đời đó còn sống, cửa sổ có focus), rồi qua [`text_input_event`] như văn bản độc lập (ô phải còn đang
//! focus, không vô hiệu): dán là chữ đã chốt, còn lệnh xoá của lần cắt (khi đọc lại khớp chuỗi đã ghi) tới `respond` của ô
//! lúc đó, không phải trong sự kiện phím.
//!
//! # Danh sách (`list`)
//!
//! Mô hình và quy tắc đầy đủ ở `crate::widgets::list`; ở đây chỉ phần ghép vào luồng input. Danh sách là **một** node
//! focus được (`Behavior::List`, một điểm dừng của Tab) và mỗi hàng là con có khoá (`Behavior::ListEntry`, **không** focus
//! được, là đích con trỏ). Không có đường input thứ hai: mọi thứ đi qua các hàm sẵn có và đúng một hàm riêng cho mỗi việc.
//! - **Vùng**: hàng là node của chỉ mục như mọi widget, nên hit-test, hover, nhấn (capture), phạm vi modal, vùng rỗng khi cuộn
//!   khỏi khung và `interactive_ids` dùng đúng định nghĩa vùng ở [`hit_rect`]; danh sách không tự tính vùng nào. Bàn phím thì
//!   đi qua **cả** danh sách (kể cả hàng đã cuộn khỏi khung, [`InputIndex::rows`] không xét `empty`).
//! - **Nhấn** ([`press`]): danh sách chứa hàng nhận focus ([`InputIndex::focus_owner`], chỗ **duy nhất** quyết định ai nhận
//!   focus khi nhấn), hàng thành mục hoạt động (`UiRuntime::set_active_item`), và số lần nhấp của chuỗi (500 ms, cùng hàng,
//!   từ `click_step`) được ghi vào trạng thái `Pressed` của chuỗi **lúc nhấn**: hẹn giờ của chuỗi có thể đã hết khi nhả. Không
//!   cuộn (nhấp chuột không xin cuộn, xem mục "Cuộn").
//! - **Nhả** ([`release`]): cú nhấp khi nhả trên đúng hàng đã nhấn (chủ capture): `widgets::list::click` theo số lần nhấp
//!   (lẻ chọn / thu-mở nhóm, chẵn kích hoạt). Hàng bị gỡ, vô hiệu, bị che bởi modal hay cuộn khỏi khung giữa lúc nhấn và nhả
//!   mất capture ở [`settle_capture`] nên lần nhả không còn chủ và không phát gì; mất focus cửa sổ huỷ chuỗi. Nhấn hàng A rồi nhả ra ngoài hàng thì chuỗi về `Idle`: lần nhấp A kế tiếp trong 500 ms là lần 1 (chọn), không phải lần 2.
//! - **Widget trong ô** (`TableRow::widget`) là con của hàng, nhận con trỏ và focus như mọi widget; nhấn nó cũng làm hàng thành mục
//!   hoạt động. Tab chỉ dừng ở widget của hàng hoạt động ([`is_active_row`]).
//! - **Phím** khi danh sách có focus: ↑/↓/Home/End/Enter/Space/←/→ (không kèm Ctrl/Alt/Logo) là hành động mặc định của widget
//!   (bước 1.5, hoặc 1.3 nếu app đặt `KeyCapture`), qua **một** hàm [`list_navigate`] cho cả lần nhấn và lần lặp. Lần lặp
//!   của ↑/↓/Home/End dời tiếp (đích `KeyDest::Widget(danh sách)`, còn trong phạm vi focus, không vô hiệu, không vùng rỗng:
//!   cùng điều kiện với `ScrollView`); Enter, Space, ←, → không lặp (không kích hoạt hay thu/mở lại). Phím khác (PageUp/Down,
//!   Ctrl+…, chữ) và `TextInput`/`Ime*` bị nuốt như ở nút (`forwards_unhandled` là `false`); riêng ở `Menu`, lần nhấn một chữ dời
//!   mục hoạt động tới mục kế tiếp bắt đầu bằng chữ đó ([`list_jump`]), lần lặp thì không.
//! - **Cuộn**: dời mục hoạt động báo `ScrollIntent::KeyboardFocus(danh sách)` (cùng nguồn với Tab), nên bộ phân xử U7 quyết
//!   định và `widgets::scroll::reveal` đưa hàng hoạt động ([`crate::widgets::list`]`::active_row`) vào khung ở khung kế.
//! - **Chốt khung** ([`settle_active`], ngay sau khi dựng chỉ mục): giá trị `WidgetState::active_item` luôn trỏ vào một hàng
//!   đang có (khoá cũ nếu còn, không thì mục đang chọn đầu tiên, không thì hàng đầu).
//!
//! - **Danh sách ảo** (`Behavior::List(Some(..))`, `crate::widgets::virtual_list`): cùng các hàm trên. Hàng không có node vẫn
//!   tới được bằng phím: [`with_rows`] đọc hàng qua closure thay cho chỉ mục, và mục hoạt động có thêm chỉ số
//!   (`UiRuntime::virtual_state`), ghi cùng chỗ với khoá ([`set_active_row`]).
//!
//! # Vạch chia (`split_pane`, U-SPLIT)
//!
//! Vạch là đích con trỏ và một điểm dừng của Tab, nhưng nhấn chuột lên nó không đổi focus ([`InputIndex::focus_owner`]). Nhấn bắt
//! đầu kéo bằng pointer capture như thanh cuộn; lần kéo, cỡ tạm và lúc phát `on_resize` ở [`split`]. Khi vạch đang focus: ←/→
//! (cột) hay ↑/↓ (hàng) dời nó 16 dp, Home/End tới hai mép, không kèm Ctrl/Alt/Logo, lần lặp dời tiếp ([`split::key`]); phím khác, chữ
//! và IME bị nuốt như ở nút. `split_pane` tự nó xử lý như
//! vùng chứa thường.
//!
//! # Menu ngữ cảnh (`Element::on_context_menu`)
//!
//! Nút phải và phím ContextMenu, Shift+F10 đi qua [`context_menu`]: leo từ nút trên cùng tại con trỏ (trên dải thanh cuộn: từ
//! `ScrollView` của nó) hay từ widget đang focus (danh sách: từ hàng hoạt động) lên các tổ tiên trong phạm vi modal; nút **trong
//! cùng** có đăng ký và không vô hiệu phát thông điệp. Đăng ký không làm nút thành đích con trỏ hay focus được. Canvas có bộ
//! nhận chỉ hỏi đăng ký của chính nó: có thì menu nhận nút phải và phím thay bộ nhận, không thì chúng tới bộ nhận theo mục
//! "Canvas" và đăng ký của tổ tiên không được gọi.
//!
//! # Chú thích (`Element::tooltip`)
//!
//! [`tooltip`] đọc mọi sự kiện nhưng không nhận, nuốt hay đổi sự kiện nào; chú thích đang hiện không có trong chỉ mục nên không
//! trúng hit-test và không focus được. Đích, pha và lý do ẩn ở `//!` của module đó.
//!
//! # Nhóm chọn một (`radio_group`, U-FORMS)
//!
//! Như danh sách: nhóm là **một** node focus được, mỗi mục là một con không focus được và là đích con trỏ; nhấn một mục thì nhóm
//! nhận focus ([`InputIndex::focus_owner`]), nhả trên đúng mục đó thì chọn nó ([`radio_click`]). Mũi tên chọn mục kế, quay vòng, lần lặp đi
//! tiếp; Space chọn mục hiện tại, không lặp ([`radio_key`]). Không có mục hoạt động nào được giữ ở runtime: mục hiện tại tính từ
//! `selected` của cây, hay từ mục vừa phát khi `view` chưa chạy lại ([`sent`]).
//!
//! # Chữ nhiều kiểu (`rich_text`, U-RICH-TEXT)
//!
//! Nhấn thì đặt điểm neo, giữ capture và bắt đầu kéo; vùng chọn ở `WidgetState::rich_text` đổi ngay, không có thông điệp nào cho app
//! ([`rich_text`]). Ctrl+A, Ctrl+C, Ctrl+Insert khi nó đang focus được dùng ở đây; phím khác bị nuốt (như nút).
//!
//! # Thanh trượt (`slider`, U-FORMS)
//!
//! Nhấn thì giữ capture và bắt đầu kéo; `on_change` phát ngay trong lúc kéo, cùng đường với mọi thông điệp của con trỏ ([`slider`]). Đang
//! kéo thì widget luôn ở trạng thái nhấn, dù con trỏ ở ngoài nó. Mũi tên, PageUp/PageDown, Home/End đổi giá trị, lần lặp đi tiếp; các phím đó bị
//! nuốt khi đang kéo.
//!
//! # Widget có vùng rỗng
//!
//! Widget có **vùng thấy được rỗng** là widget mà `rect` giao `clip` giao **viewport** (rect của gốc, tức cửa sổ)
//! rộng hoặc cao bằng 0 (hoặc không hữu hạn): hoặc `rect` đã có một chiều bằng 0 (kể cả viewport 0), hoặc `rect`
//! bị cắt hoàn toàn (ví dụ nút cuộn khỏi vùng nhìn của `ScrollView`), hoặc `rect` nằm hoàn toàn ngoài cửa sổ (cột
//! tràn khỏi cửa sổ, nội dung modal cao hơn cửa sổ). Một quy tắc cho mọi widget, trong modal hay không (review
//! overlay-r3). Thêm một trường hợp (overlay-r7): mọi hậu duệ của một modal **không có vùng với tới được** (rect rỗng sau
//! layout, ngoài cửa sổ, bị clip hết) có vùng rỗng, kể cả nội dung tràn ra ngoài rect của modal (layout không cắt con của
//! modal; chỉ mục input cắt chúng). Vùng rỗng không có chỗ để
//! trỏ vào, nên mọi trường hợp đều không bấm được (hit-test; `Rect::contains` đã loại `rect` kích thước 0) và không có trong
//! `interactive_ids`. Với **bàn phím** thì tuỳ lý do rỗng ([`InputNode::reachable`], ui#86):
//! - **Đã cuộn khỏi vùng nhìn** (cuộn các `ScrollView` tổ tiên thì nó hiện ra, `scroll::can_reveal`: đúng phép cuộn mà focus sẽ
//!   làm): vẫn trong thứ tự focus (Tab/Shift+Tab, `UiCx::focus`, `focus_next`/`focus_prev`, thoát focus, `initial_focus` của
//!   modal), được cuộn vào khi nhận focus, và **giữ focus** khi bị cuộn khuất. Đang khuất nó vẫn nhận phím (Enter kích hoạt
//!   nút), chữ và IME; phiên soạn không bị ngắt. Focus lại nó (Tab khi nó là widget focus được duy nhất, `UiCx::focus*`) cuộn nó
//!   về, và gõ hay dời con trỏ trong ô nhập đang khuất cũng vậy; Enter/Space trên nút đang khuất thì không. Con trỏ của ô nhập
//!   đang khuất không nhấp nháy.
//! - **Mọi lý do khác** (kích thước 0, ngoài cửa sổ, lệch ngang, bị một ô chia cắt, trong modal không có vùng): **không vào thứ
//!   tự focus** nên không nhận Enter/Space; đang focus thì **mất focus** (như khi bị vô hiệu: `settle_focus`), vùng hiện lại thì
//!   focus được lại nhưng không tự lấy lại focus.
//!
//! Khi modal mở mà không có `initial_focus`, widget đang thấy được được chọn trước widget đã cuộn khuất. Widget đang giữ pointer capture (nút
//! đang được nhấn chuột) mà có vùng rỗng ở một khung thì **mất capture** và trạng thái nhấn (`settle_capture`):
//! hiện lại trước lúc nhả cũng không phát click. Widget cắt một phần (còn vùng thấy được) vẫn đủ điều kiện.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use crate::callback::Callback;
use crate::components::kinds::dock::DockParts;
use crate::components::kinds::radio::{RadioKey, RadioSpec};
use crate::components::kinds::slider::Slider;
use crate::components::kinds::split::{SplitAxis, SplitSpec};
use crate::components::kinds::virtual_list::VirtualList;
use crate::components::{Element, ElementKind, KeyCapture, StyleProps};
use crate::engine::Error;
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{
    ButtonState, CursorIcon, Key, Modifiers, NamedKey, PhysicalKey, PointerButton, ScrollDelta,
};
use crate::engine::platform::PlatformEvent;
use crate::engine::scheduler::TimerId;
use crate::host::UiHost;
use crate::id::{Key as WidgetKey, Segment, WidgetId};
use crate::keyboard::{FocusIndex, KeyDest, Keyboard};
use crate::layout_types::intersect;
use crate::layouts::dock::DockFrame;
use crate::layouts::rich::RichLayout;
use crate::layouts::split::SplitFrame;
use crate::layouts::{LayoutTree, ScrollInfo};
use crate::runtime::{OverlayEntry, UiRuntime, resolve_elements};
use crate::shortcuts::KeyChord;
use crate::text_edit::{Preedit, TextEditState};
use crate::themes::Theme;
use crate::widget_state::canvas::{ClickStep, ClickTimers, CountOn, Life};
use crate::widget_state::scroll::{EndState, ScrollIntent};
use crate::widgets::canvas::{Canvas, CanvasEvent, EventCtx, ime_area_absolute, translate};
use crate::widgets::list::{self, EntryFacts, ListKey, RowSource};
use crate::widgets::scroll;
use crate::widgets::tabs::{TabBar, TabFrame, TabFrames, TabHit, TabResponse, TabTarget};
use crate::widgets::text_area::{self, AreaFrames, AreaSpec, TextArea};
use crate::widgets::text_input::{
    CaretMetrics, FrameInput, FrameSpec, TextEvent, TextFrames, TextInput, frame_of,
};
use crate::widgets::virtual_list::VirtualRows;

mod context_menu;
pub(crate) mod dock;
pub(crate) mod rich_text;
mod sent;
mod slider;
pub(crate) mod split;
pub(crate) mod tooltip;

/// Khoảng chờ nhận diện nhấp đúp (đếm bằng hẹn giờ của UI).
pub(crate) const DOUBLE_CLICK: Duration = Duration::from_millis(500);

/// Hợp phím thoát focus mặc định.
const DEFAULT_FOCUS_ESCAPE: &str = "Ctrl+Shift+F6";

// ---------------------------------------------------------------------------------------------
// Chỉ mục input
// ---------------------------------------------------------------------------------------------

/// Cách một loại widget phản ứng với input. Mỗi widget mới thêm một biến thể ở đây và một nhánh ở
/// [`behavior_of`].
#[derive(Debug, Clone)]
pub(crate) enum Behavior<Msg> {
    /// Không có hành vi riêng (vùng chứa, nhãn).
    Inert,
    /// Nút: nhấp hoặc Enter/Space phát `on_press`.
    Button { on_press: Option<Msg> },
    /// Lớp phủ (`Modal`, `Popup`: cùng một hành vi, chỉ khác chỗ đặt và vẽ): nhấp lên scrim (chính nút `modal`) phát `on_dismiss`; Esc cũng vậy (bước 1.6).
    Modal {
        on_dismiss: Option<Msg>,
        /// Khóa của widget nhận focus khi modal mở.
        initial_focus: Option<WidgetKey>,
    },
    /// Canvas: sự kiện đi tới bộ nhận của nó (mục "Canvas" ở `//!`).
    Canvas(Canvas<Msg>),
    /// Vùng cuộn dọc (`ScrollView`) hay ngang (`ScrollRow`): con lăn, kéo thanh cuộn (luôn); khi đang focus thì
    /// PageUp/PageDown/Home/End và mũi tên dọc trục của nó cuộn nó, phím khác bị nuốt (như nút).
    Scroll(SplitAxis),
    /// Thanh tab: nhấp, nút giữa, con lăn và phím theo các hàm thuần của `TabBar` (mục "Thanh tab" ở `//!`).
    /// Là bản sao của thanh trong cây (O(số tab) mỗi lần dựng khung, cùng bậc với `view` dựng thanh).
    TabBar(Box<TabBar<Msg>>),
    /// Ô nhập văn bản: phím, chữ, IME, nhấn và kéo chuột đi tới `widgets::text_input::respond` qua cổng giao (mục "Ô nhập
    /// văn bản" ở `//!`). `style` là kiểu dáng của phần tử (kiểu chữ để đo và vẽ: `StyleProps::text_style`).
    TextInput {
        spec: Box<TextInput<Msg>>,
        style: StyleProps,
    },
    /// Danh sách (`list`): phím điều hướng theo `widgets::list::respond`, mục hoạt động ở `WidgetState::active_item`
    /// (mục "Danh sách" ở `//!`). Các hàng là con của nó trong chỉ mục. `Some`: danh sách ảo (`virtual_list`), chỉ một phần
    /// hàng là con và phần còn lại đọc qua closure của nó; mọi hành vi khác giống nhau.
    List(Option<Box<VirtualList<Msg>>>),
    /// Một hàng của danh sách: nhấp (chọn, kích hoạt khi nhấp đúp, thu/mở nhóm) theo `widgets::list::click`. Chỉ giữ dữ kiện
    /// input (khoá, thông điệp), không giữ chữ hiển thị.
    ListEntry(Box<EntryFacts<Msg>>),
    /// Ô soạn nhiều dòng: như `TextInput`, tới `widgets::text_area::respond` qua cổng giao; con lăn cuộn chữ của nó.
    TextArea {
        spec: Box<TextArea<Msg>>,
        style: StyleProps,
    },
    /// Vùng chứa của các ô và vạch (`split_pane`): tự nó không phản ứng; vạch đọc cỡ và thông điệp ở đây ([`split`]).
    SplitPane(Box<SplitSpec<Msg>>),
    /// Vạch giữa hai ô: kéo để đổi cỡ ([`split`]).
    Splitter(SplitAxis),
    /// Ô đánh dấu và công tắc: nhấp hoặc Space phát `on_toggle`. Khác nút: Enter không làm gì.
    Checkbox { on_toggle: Msg },
    /// Nhóm chọn một: mũi tên và Space chọn mục ([`radio_key`]). Các mục là con của nó trong chỉ mục.
    RadioGroup(Box<RadioSpec<Msg>>),
    /// Một mục của nhóm: nhấp chọn nó ([`radio_click`]); chỉ số là thứ tự của nó trong nhóm.
    Radio,
    /// Thanh trượt: kéo và phím ở [`slider`].
    Slider(Box<Slider<Msg>>),
    /// Vùng chứa của một `dock`: như `SplitPane`, vạch đọc tỉ lệ và thông điệp ở đây ([`split`]).
    Dock(Box<DockParts<Msg>>),
    /// Chữ nhiều kiểu chọn được: kéo, nhấp đúp, phím chọn hết và chép ở [`rich_text`]; vùng chọn ở `WidgetState::rich_text`.
    RichText,
}

/// Không có nhánh `_`: thêm biến thể mới ở `ElementKind` phải thêm nhánh ở đây (quy tắc điểm nối). `style`: kiểu
/// dáng của phần tử (ô nhập văn bản đo chữ theo nó).
fn behavior_of<Msg: Clone>(kind: &ElementKind<Msg>, style: &StyleProps) -> Behavior<Msg> {
    match kind {
        ElementKind::Button { on_press, .. } => Behavior::Button {
            on_press: on_press.clone(),
        },
        ElementKind::Modal {
            on_dismiss,
            initial_focus,
            ..
        }
        | ElementKind::Popup {
            on_dismiss,
            initial_focus,
            ..
        } => Behavior::Modal {
            on_dismiss: on_dismiss.clone(),
            initial_focus: initial_focus.clone(),
        },
        ElementKind::ScrollView => Behavior::Scroll(SplitAxis::Column),
        ElementKind::ScrollRow => Behavior::Scroll(SplitAxis::Row),
        ElementKind::TabBar(bar) => Behavior::TabBar(Box::new(bar.clone())),
        ElementKind::List => Behavior::List(None),
        ElementKind::VirtualList(list) => Behavior::List(Some(Box::new(list.clone()))),
        ElementKind::ListEntry(entry) => Behavior::ListEntry(Box::new(EntryFacts::from(entry))),
        ElementKind::Label { .. }
        | ElementKind::Panel
        | ElementKind::Row
        | ElementKind::Column
        | ElementKind::Stack
        | ElementKind::Table
        | ElementKind::ProgressBar(_)
        | ElementKind::Image(_) => Behavior::Inert,
        ElementKind::Checkbox(checkbox) => Behavior::Checkbox {
            on_toggle: checkbox.on_toggle.clone(),
        },
        ElementKind::RadioGroup(spec) => Behavior::RadioGroup(Box::new(spec.clone())),
        ElementKind::Radio(_) => Behavior::Radio,
        ElementKind::Slider(spec) => Behavior::Slider(Box::new(spec.clone())),
        ElementKind::RichText(rich) if rich.can_select() => Behavior::RichText,
        ElementKind::RichText(_) => Behavior::Inert,
        ElementKind::Switch(switch) => Behavior::Checkbox {
            on_toggle: switch.on_toggle.clone(),
        },
        ElementKind::SplitPane(spec) => Behavior::SplitPane(Box::new(spec.clone())),
        ElementKind::Splitter(axis) => Behavior::Splitter(*axis),
        ElementKind::Dock(parts) => Behavior::Dock(Box::new(parts.clone())),
        ElementKind::Canvas { canvas } => Behavior::Canvas(canvas.clone()),
        ElementKind::TextInput(spec) => Behavior::TextInput {
            spec: Box::new(spec.clone()),
            style: *style,
        },
        ElementKind::TextArea(spec) => Behavior::TextArea {
            spec: Box::new(spec.clone()),
            style: *style,
        },
    }
}

/// Một nút của chỉ mục: bản chụp những gì input cần, cùng thứ tự duyệt trước với cây.
#[derive(Debug, Clone)]
pub(crate) struct InputNode<Msg> {
    pub id: WidgetId,
    /// Thế hệ của đời widget lúc dựng chỉ mục (`UiRuntime::life`; 0 nếu runtime không theo dõi id này). Canvas cùng
    /// id mà khác thế hệ là canvas khác: bộ nhận của nó không nhận sự kiện của đời kia.
    generation: u64,
    /// Chỉ số của cha trong chỉ mục.
    pub parent: Option<usize>,
    /// Chỉ số ngay sau hậu duệ cuối: cây con của nút này là `[chỉ số, end)`.
    pub end: usize,
    depth: usize,
    rect: Rect,
    /// `rect` trừ đệm (từ layout của cùng khung): chỗ của rãnh thanh trượt.
    content: Rect,
    clip: Option<Rect>,
    pub behavior: Behavior<Msg>,
    /// Nội dung của một modal (con của nút `modal`): hit-test leo lên từ bên trong nó mà không gặp đích thì dừng ở đây
    /// (trả `None`) chứ không leo tới nút `modal`, nên nhấp vào chỗ trống của nội dung không bị tính là nhấp lên scrim.
    block: bool,
    /// Vô hiệu: chặn phần bên dưới nhưng không phản ứng.
    pub disabled: bool,
    /// Nhận focus (đã tính mặc định và vô hiệu).
    pub focusable: bool,
    pub capture: KeyCapture,
    /// Hình con trỏ khi rê lên.
    pub cursor: CursorIcon,
    /// Là đích của con trỏ: nhận hover, nhấn, hình con trỏ (xem `//!`).
    target: bool,
    /// Nhận click hoặc focus (nút bấm, canvas có bộ nhận, hoặc widget focus được): tham gia đếm nhấp,
    /// `interactive_ids` và kiểm vùng bấm. Chỉ có `cursor_icon` (hay canvas chỉ có `Canvas::cursor`) thì là `target`
    /// nhưng không `interactive`.
    interactive: bool,
    /// Vùng hit-test rỗng ([`InputNode::effective_hit_rect`] rộng hoặc cao 0, hoặc không hữu hạn): do `rect` có một
    /// chiều bằng 0, hoặc `rect` bị cắt hoàn toàn. Không bấm được; bàn phím xét `reachable` (xem `//!`).
    empty: bool,
    /// Bàn phím với tới được: vùng hit-test không rỗng, hoặc rỗng chỉ vì đã cuộn khỏi vùng nhìn của `ScrollView` tổ tiên
    /// (`scroll::can_reveal`). Điều kiện của thứ tự focus và của phím, chữ, IME giao cho widget; con trỏ chỉ xét `empty`.
    reachable: bool,
    /// Trạng thái cuộn và hình thanh cuộn của `ScrollView` (từ layout của cùng khung); `None` với widget khác.
    scroll: Option<ScrollInfo>,
    /// Phép chia đã áp của `split_pane` (từ layout của cùng khung); `None` với widget khác.
    split: Option<Arc<SplitFrame>>,
    /// Phép chia đã áp của một vạch trong `dock` (từ layout của cùng khung); `None` với widget khác.
    dock: Option<DockFrame>,
    /// Các dòng chữ của `RichText` (từ layout của cùng khung); `None` với widget khác.
    rich: Option<Arc<RichLayout>>,
    /// ↓ kích hoạt nút như Enter (nút của `Select`).
    down_activates: bool,
    /// Đăng ký menu ngữ cảnh ([`context_menu`]).
    on_context_menu: Option<Callback<Point, Msg>>,
    /// Chữ của chú thích ([`tooltip`]).
    tooltip: Option<Arc<str>>,
}

/// **Định nghĩa duy nhất của vùng hit-test** của một widget (review overlay-r6, overlay-r8): `rect` giao `clip` của chỉ
/// mục input. `clip` đó do [`InputIndex::build`] dựng và đã gồm mọi phép cắt: vùng cắt của tổ tiên (`ScrollView`), cửa
/// sổ (rect của gốc), và vùng rỗng của modal không có vùng với tới được (`voids`). Hit-test ([`InputNode::contains`]),
/// cờ `empty` (thứ tự focus, `interactive_ids`), [`InputIndex::effective_hit_rect`] (`Harness::click`, `audit_targets`)
/// đều đi qua hàm này; không nơi nào khác tự tính vùng bấm từ layout. `rect` không hữu hạn được trả nguyên (phép giao sẽ
/// che mất NaN/vô cực thành số hữu hạn) để nơi gọi coi nó là rỗng/vi phạm.
fn hit_rect(rect: Rect, clip: Option<Rect>) -> Rect {
    let finite = [
        rect.origin.x,
        rect.origin.y,
        rect.size.width,
        rect.size.height,
    ]
    .iter()
    .all(|v| v.is_finite());
    if !finite {
        return rect;
    }
    clip.map_or(rect, |c| intersect(c, rect))
}

impl<Msg> InputNode<Msg> {
    /// Vùng mà hit-test coi là của nút này ([`hit_rect`] trên `rect` và `clip` của chỉ mục).
    fn effective_hit_rect(&self) -> Rect {
        hit_rect(self.rect, self.clip)
    }

    fn contains(&self, p: Point) -> bool {
        self.effective_hit_rect().contains(p)
    }
}

/// Chỉ số các nút `modal` theo thứ tự duyệt trước: lớp dưới trước, lớp trên sau (thứ tự vẽ).
///
/// **Không lọc theo vùng với tới được** (chính sách overlay-r6): modal có vùng hit-test rỗng (rect rỗng sau layout,
/// ngoài cửa sổ, bị clip hết) vẫn là một tầng và vẫn có thể là phạm vi input. Lý do: modal đang mở mà người dùng không
/// thấy vẫn phải chặn nền (không để họ bấm hay Tab vào thứ họ đang bị hứa là bị che); mọi hậu duệ của nó bị
/// [`InputIndex::build`] cắt theo vùng rỗng đó (overlay-r7, kể cả nội dung `Fixed` tràn ra ngoài rect của modal) nên
/// không ai nhận focus hay trúng hit-test, và Esc vẫn đóng được qua [`InputIndex::top_modal`]. Loại nó khỏi danh sách sẽ
/// để nền nhận input ngầm.
fn modal_layers<Msg>(nodes: &[InputNode<Msg>]) -> impl Iterator<Item = usize> + '_ {
    nodes
        .iter()
        .enumerate()
        .filter(|(_, node)| matches!(node.behavior, Behavior::Modal { .. }))
        .map(|(i, _)| i)
}

/// Hook phạm vi focus và **định nghĩa duy nhất của "modal trên cùng"**: chỉ số của nút `modal` đứng sau cùng theo thứ
/// tự duyệt trước (nằm trên cùng khi vẽ), nếu có; không có modal thì phạm vi là cả cây. Tab/Shift+Tab, hit-test,
/// `UiCx::focus`, Esc (bước 1.6, qua [`InputIndex::top_modal`]) và việc ai nhận focus khi modal mở
/// ([`settle_overlays`]) đều đọc giá trị này; thứ tự **mở** không quyết định gì. Nút `modal` đứng sau cùng không bao giờ
/// là tổ tiên của modal khác (hậu duệ đứng sau tổ tiên).
fn focus_scope_root<Msg>(nodes: &[InputNode<Msg>]) -> Option<usize> {
    modal_layers(nodes).last()
}

/// Chỉ mục input của một khung đã dựng: dựng cùng lúc với layout, thay thế cùng lúc.
#[derive(Debug, Clone)]
pub(crate) struct InputIndex<Msg> {
    pub nodes: Vec<InputNode<Msg>>,
    by_id: HashMap<WidgetId, usize>,
    pub focus: FocusIndex,
    scope: Option<Range<usize>>,
    /// Chỉ số (trong `nodes`, cũng là chỉ số node của layout: cùng thứ tự duyệt trước) của các hàng danh sách
    /// (`ElementKind::ListEntry`) **thấy được** (`painter::visible` trên node layout của chúng: đúng các hàng mà `paint` vẽ),
    /// tăng dần: ghi trong chính lượt dựng chỉ mục (`build`, dựng lại cùng layout ở mỗi lần dựng lại hay layout lại), để
    /// `UiApp` không phải duyệt cây tìm hàng cần đo ở mỗi khung (Codex list-measure-r3 #3, r5 #3).
    list_rows: Vec<usize>,
    /// Thứ tự của mỗi nút trong các con của cha nó (gốc: 0): cùng `parent`, cho đường từ gốc tới một hàng
    /// ([`InputIndex::parent_slot`]).
    ordinals: Vec<usize>,
    /// Vùng cuộn có đăng ký `Element::on_end_change` (chỉ số trong `nodes`, tăng dần): [`end_changes`] chạy ở mọi khung nên không
    /// duyệt cả cây.
    end_reports: Vec<(usize, Callback<bool, Msg>)>,
    /// Có nút nào mang chú thích không: không thì [`tooltip::sync`] không tìm gì.
    has_tooltips: bool,
}

impl<Msg> Default for InputIndex<Msg> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            by_id: HashMap::new(),
            focus: FocusIndex::default(),
            scope: None,
            list_rows: Vec::new(),
            ordinals: Vec::new(),
            end_reports: Vec::new(),
            has_tooltips: false,
        }
    }
}

impl<Msg: Clone> InputIndex<Msg> {
    /// Dựng chỉ mục từ cây, layout và runtime (đã `reconcile` cây này) của cùng một khung. Cây trùng khóa (đã bị
    /// `reconcile` chặn từ trước) cho chỉ mục rỗng.
    pub fn build(tree: &Element<Msg>, layout: &LayoutTree, runtime: &UiRuntime) -> Self {
        let Ok(resolved) = resolve_elements(tree) else {
            return Self::default();
        };
        let mut nodes: Vec<InputNode<Msg>> = Vec::with_capacity(resolved.len());
        let viewport = layout.nodes().first().map(|root| root.rect);
        let mut open: Vec<usize> = Vec::new();
        // `voids[i]`: `Some(vùng rỗng)` nếu nút `i` là hậu duệ của một modal **không có vùng với tới được** (rect rỗng sau
        // layout, rộng hoặc cao 0, hay nằm ngoài cửa sổ, bị clip hết). Hậu duệ như thế bị cắt theo vùng rỗng đó (clip của
        // chỉ mục input), nên có vùng rỗng: không focus được, không trúng hit-test (review overlay-r7). Layout của modal không
        // cắt con (`clips: false`), nên không có bước này thì nội dung `Fixed` vẫn có thể tràn vào cửa sổ dù modal không có
        // vùng nào. Modal vẫn là phạm vi input và vẫn chặn nền (overlay-r6).
        // Kèm `true` nếu modal đó rỗng chỉ vì đã cuộn khỏi vùng nhìn của `ScrollView` chứa nó: bàn phím vẫn vào được nội dung
        // của nó và cuộn nó ra (ui#86).
        let mut voids: Vec<Option<(Rect, bool)>> = Vec::with_capacity(nodes.capacity());
        let mut list_rows = Vec::new();
        let mut end_reports = Vec::new();
        // `kids[p]`: số con của nút `p` đã gặp (thứ tự của con kế tiếp).
        let mut kids: Vec<usize> = Vec::with_capacity(nodes.capacity());
        let mut ordinals: Vec<usize> = Vec::with_capacity(nodes.capacity());
        for (i, (id, element)) in resolved.into_iter().enumerate() {
            let depth = id.depth();
            while let Some(&top) = open.last()
                && nodes[top].depth >= depth
            {
                nodes[top].end = i;
                open.pop();
            }
            let parent = open.last().copied();
            open.push(i);
            ordinals.push(parent.map_or(0, |p| {
                kids[p] += 1;
                kids[p] - 1
            }));
            kids.push(0);
            let void = parent.and_then(|p| {
                let up = &nodes[p];
                voids[p].or_else(|| {
                    (matches!(up.behavior, Behavior::Modal { .. }) && up.empty).then(|| {
                        // Rect cỡ 0 tại góc vùng của modal (gốc toạ độ nếu không hữu hạn): giao với nó luôn rỗng.
                        let at = up.effective_hit_rect().origin;
                        let at = if at.x.is_finite() && at.y.is_finite() {
                            at
                        } else {
                            Point::new(0.0, 0.0)
                        };
                        let scrolled_out = viewport
                            .is_some_and(|view| scroll::can_reveal(layout.nodes(), p, view));
                        (Rect::new(at, Size::new(0.0, 0.0)), scrolled_out)
                    })
                })
            });
            voids.push(void);
            let ((rect, content), clip, empty, scroll, (divided, dock, rich), painted) =
                layout.get(&id).map_or(
                    (
                        Default::default(),
                        None,
                        false,
                        None,
                        (None, None, None),
                        false,
                    ),
                    |node| {
                        // Vùng nhìn của MỌI widget bị cắt theo viewport (rect của gốc): widget nằm hoàn toàn ngoài
                        // cửa sổ có vùng rỗng, trong modal hay không (mục "Widget có vùng rỗng" ở `//!`); hậu duệ của
                        // modal không có vùng với tới được bị cắt hết (`voids`).
                        let clip = match (viewport, void) {
                            (_, Some((cut, _))) => Some(cut),
                            (Some(view), None) => {
                                Some(node.clip.map_or(view, |c| intersect(c, view)))
                            }
                            (None, None) => node.clip,
                        };
                        // Định nghĩa duy nhất (`hit_rect`), trên đúng `rect` và `clip` mà nút này sẽ lưu.
                        let visible = hit_rect(node.rect, clip).size;
                        // `!(rộng > 0 && cao > 0)` chứ không phải `rộng <= 0 || cao <= 0`: NaN cũng là rỗng.
                        // `rect` kích thước 0 mà không bị cắt cũng là vùng rỗng.
                        let empty = !(visible.width > 0.0 && visible.height > 0.0);
                        (
                            (node.rect, node.content),
                            clip,
                            empty,
                            node.scroll,
                            (node.split.clone(), node.dock, node.rich.clone()),
                            crate::painter::visible(node),
                        )
                    },
                );
            let behavior = behavior_of(element.kind(), element.style_props());
            if painted && matches!(behavior, Behavior::ListEntry(_)) {
                list_rows.push(i);
            }
            if scroll.is_some()
                && let Some(report) = element.end_change()
            {
                end_reports.push((i, report.clone()));
            }
            // Hậu duệ của modal không có vùng (`void`) chỉ cuộn ra được khi chính modal cuộn ra được. `layout` cùng thứ tự
            // duyệt trước với cây.
            let reachable = !empty
                || (void.is_none_or(|(_, scrolled_out)| scrolled_out)
                    && element.is_focusable()
                    && layout.nodes().get(i).is_some_and(|node| node.id == id)
                    && viewport.is_some_and(|view| scroll::can_reveal(layout.nodes(), i, view)));
            let focusable = element.is_focusable() && reachable;
            let props = element.interaction_props();
            let is_modal = matches!(behavior, Behavior::Modal { .. });
            let block = parent.is_some_and(|p| matches!(nodes[p].behavior, Behavior::Modal { .. }));
            // Nhận nút chính và phát gì đó: nút bấm, thanh tab, và canvas có bộ nhận (kể cả `focusable(false)`).
            // Canvas chỉ có hình con trỏ thì không, như nhãn chỉ có `cursor_icon`.
            let clickable = match &behavior {
                Behavior::Button { .. }
                | Behavior::Checkbox { .. }
                | Behavior::Slider(_)
                | Behavior::RichText
                | Behavior::Radio
                | Behavior::TabBar(_)
                | Behavior::TextInput { .. }
                | Behavior::TextArea { .. }
                | Behavior::ListEntry(_)
                | Behavior::Splitter(_) => true,
                Behavior::Canvas(canvas) => canvas.on_event.is_some(),
                // Nút `modal` là đích con trỏ (scrim, `target` dưới đây) nhưng không phải widget tương tác. Danh sách tự nó
                // chỉ tương tác khi focus được (các hàng của nó là đích nhấp); nhóm chọn một cũng vậy.
                Behavior::Inert
                | Behavior::Scroll(_)
                | Behavior::Modal { .. }
                | Behavior::List(_)
                | Behavior::RadioGroup(_)
                | Behavior::SplitPane(_)
                | Behavior::Dock(_) => false,
            };
            let interactive = clickable || focusable;
            // Mặc định của loại widget: nút và thanh tab là bàn tay; canvas theo `Canvas::cursor`, giữ thêm phím của
            // `Canvas::key_capture`, và là đích con trỏ khi có bộ nhận hoặc hình con trỏ riêng.
            let (default_cursor, kind_capture, kind_target) = match &behavior {
                Behavior::Button { .. }
                | Behavior::Checkbox { .. }
                | Behavior::Slider(_)
                | Behavior::Radio
                | Behavior::TabBar(_)
                | Behavior::ListEntry(_) => {
                    let inert =
                        matches!(&behavior, Behavior::ListEntry(facts) if facts.is_content());
                    let cursor = if inert {
                        CursorIcon::Default
                    } else {
                        CursorIcon::Pointer
                    };
                    (cursor, KeyCapture::NONE, false)
                }
                Behavior::RichText => (CursorIcon::Text, KeyCapture::NONE, false),
                Behavior::Splitter(axis) => (split::cursor_for(*axis), KeyCapture::NONE, false),
                Behavior::Canvas(canvas) => (
                    canvas.cursor,
                    canvas.key_capture,
                    canvas.on_event.is_some() || canvas.cursor != CursorIcon::Default,
                ),
                // Ô nhập: con trỏ chữ; giữ mũi tên, Home/End (Enter, Esc khi có thông điệp: `TextInput::key_capture`).
                Behavior::TextInput { spec, .. } => (CursorIcon::Text, spec.key_capture(), false),
                // Ô nhiều dòng: con trỏ chữ; giữ mũi tên, Home/End, PageUp/PageDown, Enter (`TextArea::key_capture`).
                Behavior::TextArea { spec, .. } => (CursorIcon::Text, spec.key_capture(), false),
                Behavior::Inert
                | Behavior::Scroll(_)
                | Behavior::Modal { .. }
                | Behavior::List(_)
                | Behavior::RadioGroup(_)
                | Behavior::SplitPane(_)
                | Behavior::Dock(_) => (CursorIcon::Default, KeyCapture::NONE, false),
            };
            nodes.push(InputNode {
                generation: runtime.generation(&id).unwrap_or(0),
                id,
                parent,
                end: 0,
                depth,
                rect,
                content,
                clip,
                behavior,
                block,
                disabled: element.is_disabled(),
                focusable,
                capture: props.key_capture.union(kind_capture),
                cursor: props.cursor.unwrap_or(default_cursor),
                // Nút `modal` là đích của con trỏ (scrim): nhận hover, nhấn, nhấp để phát `on_dismiss`.
                target: interactive || props.cursor.is_some() || kind_target || is_modal,
                interactive,
                empty,
                reachable,
                scroll,
                split: divided,
                dock,
                rich,
                down_activates: element.down_activates(),
                on_context_menu: element.context_menu().cloned(),
                tooltip: element.tooltip_text().cloned(),
            });
        }
        let len = nodes.len();
        for top in open {
            nodes[top].end = len;
        }
        let scope = focus_scope_root(&nodes).map(|root| root..nodes[root].end);
        Self {
            list_rows,
            ordinals,
            end_reports,
            ..Self::with_scope(nodes, scope)
        }
    }
}

/// Thứ tự focus: widget focus được (duyệt trước) trong phạm vi `scope` (`None`: cả cây). `build` truyền cây con
/// của [`focus_scope_root`] (nút `modal` đứng sau cùng theo thứ tự cây, `None` khi không có modal); là hàm thuần nên
/// test cũng truyền được phạm vi tuỳ ý qua [`InputIndex::with_scope`].
fn focus_order<Msg>(nodes: &[InputNode<Msg>], scope: Option<&Range<usize>>) -> FocusIndex {
    let range = scope.cloned().unwrap_or(0..nodes.len());
    let focusable = || nodes[range.clone()].iter().filter(|node| node.focusable);
    let order = focusable().map(|node| node.id.clone()).collect();
    let hidden = if focusable().any(|node| node.empty) {
        focusable().map(|node| node.empty).collect()
    } else {
        Vec::new()
    };
    FocusIndex::new(order).with_hidden(hidden)
}

/// Các widget của [`focus_order`] nằm trong hàng của một danh sách (widget trong ô): (thứ tự trong đó, danh sách, khoá của hàng).
fn focus_rows<Msg>(
    nodes: &[InputNode<Msg>],
    scope: Option<&Range<usize>>,
) -> Vec<(usize, WidgetId, WidgetKey)> {
    let range = scope.cloned().unwrap_or(0..nodes.len());
    let focusable = range.filter(|&i| nodes[i].focusable);
    focusable
        .enumerate()
        .filter_map(|(at, i)| {
            let (row, facts) = row_around(nodes, i)?;
            Some((at, nodes[row.parent?].id.clone(), facts.key.clone()))
        })
        .collect()
}

/// Hàng danh sách gần nhất chứa nút `i` (kể cả chính nó).
fn row_around<Msg>(
    nodes: &[InputNode<Msg>],
    i: usize,
) -> Option<(&InputNode<Msg>, &EntryFacts<Msg>)> {
    std::iter::successors(Some(i), |&at| nodes[at].parent).find_map(|at| {
        match &nodes[at].behavior {
            Behavior::ListEntry(facts) => Some((&nodes[at], &**facts)),
            _ => None,
        }
    })
}

/// Hàng `row` có là hàng hoạt động của danh sách `list` không: điều kiện để Tab dừng ở widget trong ô của nó.
pub(crate) fn is_active_row(runtime: &UiRuntime, list: &WidgetId, row: &WidgetKey) -> bool {
    let state = runtime.state(list);
    state.and_then(|state| state.active_item.as_ref()) == Some(row)
}

impl<Msg> InputIndex<Msg> {
    /// Chỉ mục từ các nút đã dựng và phạm vi focus (`None`: cả cây). `build` truyền phạm vi của
    /// [`focus_scope_root`]; test truyền phạm vi tuỳ ý.
    fn with_scope(nodes: Vec<InputNode<Msg>>, scope: Option<Range<usize>>) -> Self {
        let has_tooltips = nodes.iter().any(|node| node.tooltip.is_some());
        let focus = focus_order(&nodes, scope.as_ref());
        let rows = focus_rows(&nodes, scope.as_ref());
        let by_id = nodes
            .iter()
            .enumerate()
            .map(|(i, node)| (node.id.clone(), i))
            .collect();
        Self {
            nodes,
            by_id,
            focus: focus.with_rows(rows),
            scope,
            list_rows: Vec::new(),
            ordinals: Vec::new(),
            end_reports: Vec::new(),
            has_tooltips,
        }
    }

    /// Chỉ số node của các hàng danh sách thấy được, tăng dần (ghi khi dựng, không duyệt lại; rỗng: không hàng nào cần
    /// vẽ).
    pub fn list_rows(&self) -> &[usize] {
        &self.list_rows
    }

    /// (Cha, thứ tự trong các con của cha) của nút thứ `i`; gốc hay ngoài chỉ mục: `None`.
    pub fn parent_slot(&self, i: usize) -> Option<(usize, usize)> {
        Some((self.nodes.get(i)?.parent?, *self.ordinals.get(i)?))
    }

    /// Nút của widget `id`.
    pub fn node(&self, id: &WidgetId) -> Option<&InputNode<Msg>> {
        self.by_id.get(id).map(|&i| &self.nodes[i])
    }

    /// Chỉ số của nút `id` trong `nodes`.
    fn position(&self, id: &WidgetId) -> Option<usize> {
        self.by_id.get(id).copied()
    }

    /// Danh sách chứa hàng `node`: cha trực tiếp của nó nếu là danh sách (hàng đứng một mình thì không có).
    fn list_of(&self, node: &InputNode<Msg>) -> Option<&InputNode<Msg>> {
        node.parent
            .map(|parent| &self.nodes[parent])
            .filter(|parent| matches!(parent.behavior, Behavior::List(_)))
    }

    /// Nhóm chứa mục `node` cùng dữ liệu của nhóm; `None` với mục đứng một mình hay widget khác.
    fn radio_group_of(&self, node: &InputNode<Msg>) -> Option<(&InputNode<Msg>, &RadioSpec<Msg>)> {
        let group = &self.nodes[node.parent?];
        match (&node.behavior, &group.behavior) {
            (Behavior::Radio, Behavior::RadioGroup(spec)) => Some((group, spec)),
            _ => None,
        }
    }

    /// Widget nhận focus khi nhấn chuột vào `node`: chính nó nếu focus được; hàng danh sách thì danh sách chứa nó (hàng
    /// không focus được: danh sách là một điểm dừng), mục của nhóm chọn một thì nhóm. **Chỗ duy nhất** quyết định ai nhận focus khi nhấn.
    fn focus_owner<'a>(&'a self, node: &'a InputNode<Msg>) -> Option<&'a InputNode<Msg>> {
        match node.behavior {
            Behavior::ListEntry(_) => self.list_of(node).filter(|list| list.focusable),
            Behavior::Radio => self
                .radio_group_of(node)
                .map(|(group, _)| group)
                .filter(|group| group.focusable),
            // Kéo vạch không lấy focus của ô đang gõ (Tab vẫn tới vạch).
            Behavior::Splitter(_) => None,
            Behavior::Inert
            | Behavior::SplitPane(_)
            | Behavior::Dock(_)
            | Behavior::Button { .. }
            | Behavior::Checkbox { .. }
            | Behavior::Slider(_)
            | Behavior::RichText
            | Behavior::RadioGroup(_)
            | Behavior::Modal { .. }
            | Behavior::Canvas(_)
            | Behavior::Scroll(_)
            | Behavior::TabBar(_)
            | Behavior::List(_)
            | Behavior::TextInput { .. }
            | Behavior::TextArea { .. } => Some(node).filter(|node| node.focusable),
        }
    }

    /// Các hàng của danh sách ở chỉ số `list` (con trực tiếp là hàng) mà bàn phím tới được, theo thứ tự cây: bỏ hàng vô hiệu
    /// (mục vô hiệu và đường ngăn của menu), trừ khi cả danh sách vô hiệu.
    fn rows(&self, list: usize) -> Vec<&EntryFacts<Msg>> {
        let InputNode { end, disabled, .. } = self.nodes[list];
        self.nodes[list + 1..end]
            .iter()
            .filter(|node| node.parent == Some(list) && (disabled || !node.disabled))
            .filter_map(|node| {
                if let Behavior::ListEntry(facts) = &node.behavior {
                    Some(&**facts)
                } else {
                    None
                }
            })
            .collect()
    }

    fn range(&self) -> Range<usize> {
        self.scope.clone().unwrap_or(0..self.nodes.len())
    }

    /// Chỉ số của nút trên cùng chứa `p` (theo thứ tự vẽ ngược, trong phạm vi), kể cả nút không phải đích con
    /// trỏ. Cuộn (con lăn, thanh cuộn) leo lên từ đây để tìm `ScrollView`.
    fn top_at(&self, p: Point) -> Option<usize> {
        self.range().rev().find(|&i| self.nodes[i].contains(p))
    }

    /// Đích con trỏ tại `p`: nút trên cùng chứa `p` (theo thứ tự vẽ ngược, trong phạm vi), rồi leo lên nút
    /// bấm được gần nhất. `None` nếu không có.
    pub fn hit(&self, p: Point) -> Option<&InputNode<Msg>> {
        let lo = self.range().start;
        let mut current = self.top_at(p);
        while let Some(i) = current {
            let node = &self.nodes[i];
            if node.target {
                return Some(node);
            }
            // Nội dung của modal không có đích nào ở đây: dừng, không leo tới nút `modal` (scrim).
            if node.block {
                return None;
            }
            current = node.parent.filter(|&parent| parent >= lo);
        }
        None
    }

    /// Mọi widget nhận click hoặc focus (không vô hiệu, không có vùng rỗng: phần thấy được trong cửa sổ không rỗng)
    /// trong phạm vi modal (cả cây nếu không có modal), theo thứ tự cây. Nhãn chỉ có `cursor_icon` không tính. Widget
    /// nằm dưới một modal hay hoàn toàn ngoài cửa sổ không tính: người dùng không với tới được.
    pub fn interactive_ids(&self) -> Vec<WidgetId> {
        self.nodes[self.range()]
            .iter()
            .filter(|n| n.interactive && !n.disabled && !n.empty)
            .map(|n| n.id.clone())
            .collect()
    }

    /// Vùng mà hit-test ([`InputIndex::hit`]) coi là của widget `id` ([`InputNode::effective_hit_rect`]: hộp giao
    /// clip của chỉ mục, tức đã cắt theo tổ tiên, cửa sổ và modal không có vùng với tới được). `None` nếu `id` không có
    /// trong chỉ mục. Không xét phạm vi modal hay widget khác che lên. Là nguồn duy nhất cho `Harness::click` và
    /// `audit_targets`.
    pub fn effective_hit_rect(&self, id: &WidgetId) -> Option<Rect> {
        self.node(id).map(InputNode::effective_hit_rect)
    }

    /// Trục của vạch `id`; `None` nếu `id` không phải vạch của `split_pane` hay `dock`.
    pub fn splitter_axis(&self, id: &WidgetId) -> Option<SplitAxis> {
        self.node(id)
            .and_then(|node| split::axis_of(&node.behavior))
    }

    /// Modal trên cùng (phạm vi focus và hit-test hiện tại), nếu có.
    fn top_modal(&self) -> Option<&InputNode<Msg>> {
        self.scope
            .as_ref()
            .map(|range| &self.nodes[range.start])
            .filter(|node| matches!(node.behavior, Behavior::Modal { .. }))
    }

    /// Widget `id` nằm trong phạm vi focus và hit-test hiện tại (cả cây nếu không có modal).
    fn in_scope(&self, id: &WidgetId) -> bool {
        self.by_id.get(id).is_some_and(|i| self.range().contains(i))
    }
}

// ---------------------------------------------------------------------------------------------
// Trạng thái input của UiApp
// ---------------------------------------------------------------------------------------------

/// Một lần kéo con trượt thanh cuộn: chủ capture là `ScrollView` `owner`. Độ lệch khi kéo là `anchor_offset` cộng độ dời
/// dọc của con trỏ từ `anchor` (quy ra độ lệch theo hành trình con trượt): nhấn trên con trượt thì `anchor` là điểm
/// nhấn và `anchor_offset` là độ lệch lúc nhấn (nên phần dư của phép làm tròn đỉnh con trượt đã vẽ nằm lại trong nó);
/// nhấn ngoài con trượt thì con trượt nhảy về giữa con trỏ, `anchor` là giữa con trượt đã kẹp. Chỉ có hiệu lực khi
/// capture còn thuộc `owner`; bị đặt lại ở mỗi lần nhấn, nhả và mất focus cửa sổ.
///
/// Một lần kéo dùng **một** hình học (`geometry`), ghi lúc nhấn từ con trượt đang vẽ, không đọc lại từ khung sau. Lần rê
/// **neo lại** (`anchor` = toạ độ lần rê trước `last`, `anchor_offset` = độ lệch runtime, hình học của khung mới) khi
/// và chỉ khi điểm neo cũ không còn cho độ lệch liên tục: hình học đổi (`track_len` hay `max_offset` của khung mới khác bản
/// ghi: nội dung, vùng nhìn hay scale đổi), hoặc độ lệch runtime khác `written` (giá trị lần kéo ghi sau cùng: một nguồn
/// khác đã đổi nó, như con lăn, phím, yêu cầu cuộn đã thực hiện, hay kẹp khi nội dung co lại; bảng "Phân xử" ở
/// `crate::widgets::scroll`). Khung không có con trượt thì lần rê không làm gì. Kiểm lúc rê (không cần dọn lúc chốt
/// khung): khi cả hình học lẫn độ lệch đều khớp bản ghi thì điểm neo cũ cho đúng độ lệch đang có ở toạ độ lần rê trước,
/// nên dùng tiếp không làm nội dung nhảy.
#[derive(Debug, Clone)]
struct ScrollDrag {
    owner: WidgetId,
    anchor: f32,
    anchor_offset: f32,
    /// Toạ độ dọc của lần nhấn hay lần rê gần nhất của lần kéo này.
    last: f32,
    /// Độ lệch runtime ngay sau lần nhấn hay lần rê gần nhất của lần kéo này.
    written: f32,
    geometry: DragGeometry,
}

/// Hình học mà một lần kéo dùng để đổi độ dời của con trỏ ra độ lệch (xem [`ScrollDrag`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct DragGeometry {
    /// Chiều dài dải.
    track_len: f32,
    max_offset: f32,
    /// Hành trình của con trượt đã vẽ ([`ScrollInfo::travel`]: một số nguyên ≥ 1 pixel vật lý, nên > 0).
    span: f32,
}

impl DragGeometry {
    /// Hình học của khung đã vẽ; `None` khi và chỉ khi không có con trượt. Không có phép kiểm "kéo được" riêng: có
    /// `thumb` nghĩa là có hành trình (định nghĩa duy nhất ở `layouts::ThumbMetrics`), nên con trượt đã vẽ luôn kéo được.
    fn of(info: ScrollInfo) -> Option<Self> {
        info.thumb.map(|_| Self {
            track_len: info.axis.extent(info.track.size),
            max_offset: info.max_offset,
            span: info.travel,
        })
    }

    /// Cùng đầu vào (dải và độ lệch tối đa) với `other`: bản ghi vẫn dùng được.
    fn same_inputs(self, other: Self) -> bool {
        self.track_len == other.track_len && self.max_offset == other.max_offset
    }
}

/// Trạng thái input của **cửa sổ** (không theo widget): vị trí con trỏ, hình con trỏ đã đặt cho host, hợp phím
/// thoát, máy trạng thái bàn phím, phím bổ trợ, vùng IME host đang giữ và lần kéo thanh cuộn (U7). Trạng thái theo đời
/// canvas (đã báo, chuỗi nhấp, cỡ, vùng IME canvas muốn báo, bộ nhớ đệm) nằm ở `CanvasLife` trong runtime, không ở đây.
#[derive(Debug, Clone)]
pub(crate) struct InputState {
    pointer: Option<Point>,
    /// Con trỏ đang ở ngoài cửa sổ: đã `PointerLeft`, chưa có `PointerMoved` hay lần nhấn nút chính nào sau đó. Lần nhả
    /// nút chính tới lúc này là lần chạm bị huỷ ([`cancel_release`]). Khác `pointer.is_none()`: chưa có sự kiện con trỏ
    /// nào thì không phải ở ngoài, và nút phụ hay con lăn ghi `pointer` mà không đưa con trỏ trở lại.
    outside: bool,
    cursor: CursorIcon,
    pub focus_escape: Option<KeyChord>,
    /// Đích của phím đang giữ, chữ chờ và focus đang chờ (xem `crate::keyboard`).
    pub keyboard: Keyboard,
    /// Phím bổ trợ đang giữ (từ `ModifiersChanged`), cho sự kiện con trỏ của canvas.
    modifiers: Modifiers,
    /// Vùng IME cuối cùng **thực sự gửi cho host** (không kể ai gửi: app qua `UiCx` hay canvas đang focus). Một
    /// trạng thái chung để hai bên không lừa nhau rằng host đã giữ vùng mình (xem [`report_ime_area`]).
    pub ime_area: Option<Rect>,
    /// Đang kéo con trượt thanh cuộn (xem `ScrollDrag`).
    scroll_drag: Option<ScrollDrag>,
    /// Ô nhập mà lần nhấn nút chính **đang giữ** đã đặt con trỏ (điểm neo) thành công: chỉ ô này biến lần rê thành kéo
    /// chọn (Codex u8b-r5 #1). Chỉ `widgets::text_input::respond` bật nó (lần nhấn trúng khung đã chốt); mỗi lần nhấn
    /// hay nhả nút chính và khi cửa sổ mất focus thì tắt (cùng chỗ với `scroll_drag`). Lần nhấn không đặt được con trỏ
    /// (chưa có khung đã chốt, lần vẽ cuối lỗi) để nó tắt, nên lần rê sau khi vẽ phục hồi không chọn từ điểm neo cũ.
    pub text_drag: Option<WidgetId>,
    /// Lần nhấn/lặp phím vừa xử lý đã được một `ScrollView` dùng (chỉ đổi độ lệch cuộn, một việc layout/paint). `UiApp`
    /// đọc và xoá nó sau `key_pressed` để quyết định có dựng lại `view` không.
    pub scrolled_by_key: bool,
    /// Lần nhấn nút phụ đang giữ đã mở menu ngữ cảnh: lần nhả của nó bị nuốt ([`context_menu::pointer`]).
    context_press: bool,
    /// Chú thích đang chờ hay đang hiện.
    pub tooltip: tooltip::Tooltip,
    /// Lần nhấn nút chính và nút giữa đang giữ trên thanh tab (máy trạng thái ở [`TabPresses`]).
    presses: TabPresses,
    /// Lần kéo vạch của `split_pane` và các cỡ tạm chờ dựng lại ([`split`]).
    split: split::SplitState,
    /// Tab của `dock` đang nhấn hoặc đang kéo.
    tab_drag: Option<dock::TabDrag>,
    /// Lần kéo thanh trượt đang giữ ([`slider`]).
    slider: Option<slider::SliderDrag>,
    /// Lần kéo chọn chữ đang giữ ([`rich_text`]).
    rich_drag: Option<rich_text::RichDrag>,
    /// Mục mà mỗi `radio_group` đã phát từ lần `view` gần nhất ([`sent`]).
    radio_sent: sent::Sent<usize>,
    /// Giá trị mà mỗi `slider` đã phát từ lần `view` gần nhất ([`sent`]).
    slider_sent: sent::Sent<f64>,
    /// Focus theo bảng vừa được xin dời, chờ lần dựng khung kế ([`dock::follow_focus`]).
    dock_focus: Option<dock::FocusMove>,
    /// `Resized` của khung vừa vẽ còn chờ giao ([`next_transition`]); `UiApp` đặt sau `draw`.
    pub sizes: Option<PendingSizes>,
}

/// Nút chuột mà thanh tab nhận lần nhấn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TabButton {
    Primary,
    Middle,
}

/// Trạng thái của lần nhấn **một** nút (mục "Thanh tab" ở `//!`, bảng đầy đủ ở `changes/U-TABS.md`).
#[derive(Debug, Clone, Default, PartialEq)]
enum PressSlot {
    /// Thanh không nhận lần nhấn đang giữ (hoặc không có lần nhấn): lần nhả của nút giữa đi tiếp cho app như lần nhấn.
    #[default]
    Idle,
    /// Thanh `bar` đã nhận lần nhấn trên vùng `target` (loại vùng, **khoá** tab) của khung đã vẽ lúc nhấn: lần nhả là
    /// cú nhấp khi và chỉ khi khung đã vẽ lúc nhả còn vùng cùng loại, cùng khoá, chứa điểm nhả.
    Armed { bar: WidgetId, target: TabTarget },
    /// Thanh đã nhận lần nhấn nhưng lần nhấn mất hiệu lực trước lần nhả: lần nhả bị nuốt (app chưa từng thấy lần
    /// nhấn) và không kích hoạt gì, kể cả khi vùng đã hiện lại.
    Cancelled,
}

/// Máy trạng thái nhấn của thanh tab, một ô mỗi nút. Chuyển trạng thái:
///
/// - **nhấn** nút `b`: ô `b` = `Armed` nếu khung đã vẽ có vùng dưới con trỏ (nút giữa: thân một tab đóng được), không
///   thì `Idle`; nhấn một nút là "nhấn nút khác" với ô kia (huỷ).
/// - **nhả** nút `b`: lấy ô `b` (về `Idle`): `Armed` kích hoạt nếu khung đã vẽ còn vùng cùng loại, cùng khoá tại điểm
///   nhả; `Cancelled` bị nuốt; `Idle` (nút giữa) đi tiếp cho app.
/// - **huỷ** ([`TabPresses::cancel`], chỗ **duy nhất** đặt `Cancelled`): khung mới được vẽ mà không còn vùng của đích,
///   thanh bị gỡ/reset/vô hiệu/vùng rỗng, nút chính mất capture ([`frame_committed`]); mất focus cửa sổ
///   ([`window_focus_lost`]); lần chạm bị huỷ ([`cancel_release`], ô về `Idle` ngay vì lần nhả đã tới); nhấn nút khác.
#[derive(Debug, Clone, Default)]
struct TabPresses {
    primary: PressSlot,
    middle: PressSlot,
}

impl TabPresses {
    fn slot(&mut self, button: TabButton) -> &mut PressSlot {
        match button {
            TabButton::Primary => &mut self.primary,
            TabButton::Middle => &mut self.middle,
        }
    }

    /// Lần nhấn mới của `button`: thanh nhận nó trên `armed` (thanh, đích), hoặc không.
    fn press(&mut self, button: TabButton, armed: Option<(WidgetId, TabTarget)>) {
        *self.slot(button) = armed.map_or(PressSlot::Idle, |(bar, target)| PressSlot::Armed {
            bar,
            target,
        });
    }

    /// Lần nhả của `button`: trạng thái của lần nhấn tương ứng; ô về `Idle`.
    fn release(&mut self, button: TabButton) -> PressSlot {
        std::mem::take(self.slot(button))
    }

    /// Lần nhấn đang giữ của `button` mất hiệu lực: `Armed` thành `Cancelled` (`Idle` giữ nguyên: app đã thấy lần
    /// nhấn nên thấy cả lần nhả). Chỗ **duy nhất** đặt `Cancelled`.
    fn cancel(&mut self, button: TabButton) {
        let slot = self.slot(button);
        if matches!(slot, PressSlot::Armed { .. }) {
            *slot = PressSlot::Cancelled;
        }
    }

    fn cancel_all(&mut self) {
        self.cancel(TabButton::Primary);
        self.cancel(TabButton::Middle);
    }

    fn armed(&self, button: TabButton) -> Option<(&WidgetId, &TabTarget)> {
        let slot = match button {
            TabButton::Primary => &self.primary,
            TabButton::Middle => &self.middle,
        };
        match slot {
            PressSlot::Armed { bar, target } => Some((bar, target)),
            PressSlot::Idle | PressSlot::Cancelled => None,
        }
    }
}

/// Host vừa được thay (chạy lại trên engine mới, `UiApp::begin_rerun`): host mới chưa nhận gì từ UI. **Chỗ duy nhất**
/// đặt lại mọi trạng thái "đã gửi cho host" khi đổi host (Codex u8b-r6 #3), về đúng trạng thái của một host mới: vùng IME
/// host đang giữ (chung cho app, canvas, ô nhập: [`InputState::ime_area`]) là không có, vùng IME mỗi canvas đã báo
/// được quên (`CanvasLife::forget_host_ime`), hình con trỏ là mặc định. Không đặt lại thì lần báo đầu cho host mới bị
/// coi là trùng lần đã gửi cho host cũ và bị bỏ.
pub(crate) fn host_replaced(runtime: &mut UiRuntime, input: &mut InputState) {
    input.ime_area = None;
    input.cursor = CursorIcon::Default;
    runtime.canvas_life_mut().forget_host_ime();
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            pointer: None,
            outside: false,
            cursor: CursorIcon::Default,
            focus_escape: KeyChord::parse(DEFAULT_FOCUS_ESCAPE).ok(),
            keyboard: Keyboard::default(),
            modifiers: Modifiers::default(),
            ime_area: None,
            scroll_drag: None,
            text_drag: None,
            scrolled_by_key: false,
            context_press: false,
            tooltip: tooltip::Tooltip::default(),
            presses: TabPresses::default(),
            split: split::SplitState::default(),
            tab_drag: None,
            slider: None,
            rich_drag: None,
            radio_sent: sent::Sent::default(),
            slider_sent: sent::Sent::default(),
            dock_focus: None,
            sizes: None,
        }
    }
}

impl InputState {
    /// Một cây mới từ `view` vừa được áp: nó mang câu trả lời của app cho mọi giá trị đã phát ([`sent`]).
    pub fn view_applied(&mut self) {
        self.radio_sent.clear();
        self.slider_sent.clear();
    }

    /// `ModifiersChanged`: phím bổ trợ đang giữ (sự kiện vẫn được chuyển tiếp cho app).
    pub fn modifiers_changed(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
    }
}

/// Mỗi sự kiện tới `UiApp::handle` đi qua đây trước tiên: mọi sự kiện khác `TextInput` và `RedrawRequested` làm
/// ô văn bản hết hạn (quy tắc 3 ở `crate::keyboard`). Lần nhấn phím nạp lại ô sau khi được xử lý.
pub(crate) fn event_started(input: &mut InputState, event: &PlatformEvent) {
    if !matches!(
        event,
        PlatformEvent::TextInput(_) | PlatformEvent::RedrawRequested
    ) {
        input.keyboard.expire_text();
    }
}

/// Vị trí con trỏ đã lưu (`InputState::pointer`, nguồn của `sync_pointer` sau mỗi lần layout lại) theo **mọi** sự kiện
/// mang toạ độ: `PointerMoved`, `PointerButton` (mọi nút) và `Scroll`. Ghi ở một chỗ, trước khi định tuyến (gọi từ
/// `UiApp::handle`), nên không đường xử lý nào, kể cả đường trả về sớm, quên cập nhật. `PointerLeft` xoá nó ở
/// `pointer_left`. Ngoại lệ: lần nhả nút chính khi con trỏ đang ở ngoài cửa sổ (`InputState::outside`, cũng được xoá ở
/// đây) không dời vị trí: con trỏ vẫn ở ngoài.
///
/// `PointerMoved` tự đồng bộ hover ở `pointer_moved`. Nút và con lăn mang toạ độ **khác** vị trí đã lưu thì đồng bộ ngay
/// như một lần rê tới đó (hover, hình con trỏ, và xin khung để `commit_hover` ghi tab hover): nếu không, thanh tab chỉ
/// nhận hover sau một khung, vì nó chỉ được ghi khi runtime đã coi thanh là đang hover.
pub(crate) fn sync_pointer_position<Msg>(env: &mut Env<'_, Msg>, event: &PlatformEvent) {
    match event {
        PlatformEvent::PointerMoved { .. }
        | PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Pressed,
            ..
        } => env.input.outside = false,
        PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Released,
            ..
        } if env.input.outside => return,
        _ => {}
    }
    match event {
        PlatformEvent::PointerMoved { position } => {
            if env.input.pointer != Some(*position) {
                hover_menu_item(env, *position);
            }
            env.input.pointer = Some(*position);
        }
        PlatformEvent::PointerButton { position, .. } | PlatformEvent::Scroll { position, .. }
            if env.input.pointer != Some(*position) =>
        {
            env.input.pointer = Some(*position);
            sync_and_redraw(env);
        }
        _ => {}
    }
}

/// Mọi thứ một bước xử lý input cần. Dựng tại chỗ từ các trường rời của `UiApp` để mượn tách nhau.
pub(crate) struct Env<'a, Msg> {
    pub index: &'a InputIndex<Msg>,
    pub runtime: &'a mut UiRuntime,
    pub input: &'a mut InputState,
    pub host: &'a mut dyn UiHost,
    pub ui_timers: &'a mut UiTimers,
    /// Số dp của một "dòng" (`typography.scroll_line_height`): bước của con lăn theo dòng và của mũi tên.
    pub scroll_line: f32,
    /// `ControlTokens::focus_ring_always` của theme.
    pub focus_ring_always: bool,
    /// Khung đã vẽ của các thanh tab (lần vẽ cuối): nguồn duy nhất cho hit-test của thanh tab.
    pub frames: &'a TabFrames,
    /// Khung đã vẽ của các ô nhiều dòng (lần vẽ cuối): biên cuộn của con lăn trên ô.
    pub area_frames: &'a AreaFrames,
}

/// Kết quả một bước: thông điệp widget phát ra, có chuyển tiếp sự kiện gốc cho app không, và sự kiện chờ giao cho
/// canvas (bước định tuyến **không bao giờ** gọi bộ nhận của canvas: việc đó là của cổng `UiApp::deliver_input`).
#[derive(Debug)]
pub(crate) struct Routed<Msg> {
    pub messages: Vec<Msg>,
    pub forward: bool,
    /// Widget mà sự kiện chuyển tiếp được gửi tới (phím, văn bản, IME); `UiCx::event_target`.
    pub target: Option<WidgetId>,
    /// Đích chuyển tiếp là đích **độc lập** (lần nhấn phím, văn bản độc lập, `Ime*`): chỉ còn hiệu lực nếu lúc giao
    /// `target` vẫn đang focus và đời của nó đã nhận `FocusGained`. `false`: đi theo lần nhấn (lần lặp, lần nhả, chữ đi
    /// kèm lần nhấn), tới đúng đích đã ghi dù focus đã đổi.
    focused_only: bool,
    /// Sự kiện con trỏ chờ giao cho canvas (đích tính lúc giao, [`deliver_input`]).
    canvas: Option<CanvasInput>,
}

impl<Msg> Routed<Msg> {
    fn consumed() -> Self {
        Self {
            messages: Vec::new(),
            forward: false,
            target: None,
            focused_only: false,
            canvas: None,
        }
    }

    /// Chuyển tiếp cho app, không gắn với widget nào (con trỏ, nút phụ, cuộn...).
    fn forward() -> Self {
        Self {
            forward: true,
            ..Self::consumed()
        }
    }

    /// Chuyển tiếp cho app như một sự kiện gửi tới widget `target`, theo đích đã ghi của một lần nhấn.
    fn forward_to(target: WidgetId) -> Self {
        Self {
            forward: true,
            target: Some(target),
            ..Self::consumed()
        }
    }

    /// Như [`Routed::forward_to`] nhưng là đích độc lập: `target` là widget đang focus lúc định tuyến.
    fn forward_to_focused(target: WidgetId) -> Self {
        Self {
            focused_only: true,
            ..Self::forward_to(target)
        }
    }

    fn messages(messages: Vec<Msg>) -> Self {
        Self {
            messages,
            ..Self::consumed()
        }
    }

    /// Kèm sự kiện con trỏ chờ giao cho canvas.
    fn with_canvas(mut self, input: CanvasInput) -> Self {
        self.canvas = Some(input);
        self
    }
}

/// Một sự kiện đầu vào chờ giao cho canvas. Bước định tuyến chỉ ghi **cách tìm** đích; cổng `UiApp::deliver_input` (cổng
/// giao duy nhất, bảng thứ tự ở `changes/U-CANVAS.md`) giao mọi chuyển trạng thái đang chờ (mỗi cái rồi `on_message` của nó)
/// tới khi ổn định, **rồi** tính đích theo trạng thái lúc đó và gọi bộ nhận ([`deliver_input`]).
#[derive(Debug, Clone)]
pub(crate) enum CanvasInput {
    /// `PointerMoved`, `PointerButton` (nút chính hay phụ), `Scroll`.
    Pointer { event: PlatformEvent, to: PointerTo },
    /// Phím, `TextInput`, `Ime*` mà các bước phím đã chuyển tiếp tới canvas `target` (xem [`Routed::focused_only`]).
    Keyboard {
        event: PlatformEvent,
        target: WidgetId,
        focused_only: bool,
    },
    /// `FocusChanged`: `WindowFocus` cho canvas mà đời hiện tại đã nhận `FocusGained`.
    WindowFocus(bool),
}

/// Quy tắc chọn canvas nhận một sự kiện con trỏ (mục "Canvas" ở `//!`), áp **lúc giao**.
#[derive(Debug, Clone)]
pub(crate) enum PointerTo {
    /// Nhấn nút chính: chủ capture (vừa được đặt ở lần nhấn).
    Captor,
    /// Nhả nút chính: đời vừa nhả capture ở chính lần nhả này (kể cả khi con trỏ đã ra ngoài nó).
    Released(Life),
    /// `PointerMoved`: chủ capture nếu nó là canvas, không có capture thì canvas đang hover.
    Hover,
    /// Nút phụ, `Scroll`: canvas có bộ nhận đang giữ capture, không có capture thì canvas có bộ nhận dưới điểm này.
    Listening(Point),
}

// ---------------------------------------------------------------------------------------------
// Focus
// ---------------------------------------------------------------------------------------------

/// Ghi lại cách nhập của `event` (mục "Vòng focus" ở `//!`): nhấn nút con trỏ bất kỳ là dùng con trỏ và tắt vòng focus ngay, kể
/// cả khi focus không đổi; nhấn hay lặp phím là dùng bàn phím. Phím khoá và phím không nhận ra (phím bổ trợ đứng một mình tới ở
/// dạng đó) không tính. Chạy trước mọi callback của app và trước khi định tuyến.
pub(crate) fn note_input_method<Msg>(env: &mut Env<'_, Msg>, event: &PlatformEvent) {
    match event {
        PlatformEvent::PointerButton {
            state: ButtonState::Pressed,
            ..
        } => {
            env.runtime.set_pointer_last(true);
            show_focus_ring(env, false);
        }
        PlatformEvent::Key {
            key,
            state: ButtonState::Pressed,
            ..
        } if !matches!(
            key,
            Key::Unidentified
                | Key::Named(NamedKey::CapsLock | NamedKey::NumLock | NamedKey::ScrollLock)
        ) =>
        {
            env.runtime.set_pointer_last(false);
        }
        _ => {}
    }
}

/// Bật hay tắt vòng focus của widget đang focus, xin khung nếu có đổi.
fn show_focus_ring<Msg>(env: &mut Env<'_, Msg>, yes: bool) {
    if env.runtime.show_focus_ring(yes) {
        env.host.request_redraw();
    }
}

/// Phím điều hướng làm vòng focus hiện ra ở chỗ focus đang đứng: Tab, mũi tên, Home/End, PageUp/PageDown, không kèm
/// Ctrl/Alt/Logo. Widget đang focus giữ phím đó cho mình (`KeyCapture`: terminal) thì phím là chữ gõ của nó, không tính.
fn reveals_focus<Msg>(env: &Env<'_, Msg>, key: &Key, modifiers: Modifiers) -> bool {
    is_plain(modifiers)
        && matches!(
            key,
            Key::Named(
                NamedKey::Tab
                    | NamedKey::ArrowUp
                    | NamedKey::ArrowDown
                    | NamedKey::ArrowLeft
                    | NamedKey::ArrowRight
                    | NamedKey::Home
                    | NamedKey::End
                    | NamedKey::PageUp
                    | NamedKey::PageDown
            )
        )
        && focused_node(env.index, env.runtime).is_some_and(|node| !node.capture.holds(key))
}

/// Đặt focus và xin khung nếu có đổi (vòng focus đổi chỗ). `true` nếu có đổi.
pub(crate) fn apply_focus(
    runtime: &mut UiRuntime,
    host: &mut dyn UiHost,
    id: Option<WidgetId>,
) -> bool {
    let changed = runtime.set_focus(id);
    if changed {
        host.request_redraw();
    }
    changed
}

/// Như [`apply_focus`] nhưng cho focus do bàn phím hay app đổi (Tab, thoát focus, `UiCx::focus*`): widget vừa nhận
/// focus còn được xin cuộn vào tầm nhìn trong các `ScrollView` chứa nó (WCAG 2.4.11: vòng focus không bị che). Nhấp
/// chuột không dùng hàm này: cuộn giữa lúc nhấn và nhả làm dời nút khỏi dưới con trỏ và mất cú nhấp.
///
/// Focus không đổi mà widget đã cuộn khuất ở khung hiện tại (`focus`) thì cũng xin cuộn (ui#95). Còn thấy được thì không: lời
/// gọi đó không đổi gì, nên không thay `scroll_into_view` đang chờ của app.
pub(crate) fn apply_focus_visible(
    focus: &FocusIndex,
    runtime: &mut UiRuntime,
    host: &mut dyn UiHost,
    id: Option<WidgetId>,
) -> bool {
    let target = id.clone();
    let changed = apply_focus(runtime, host, id);
    if let Some(target) = target
        && (changed || focus.is_hidden(&target))
    {
        runtime.scroll_intent(ScrollIntent::KeyboardFocus(target));
        host.request_redraw();
    }
    changed
}

/// Sau khi dựng khung: thực hiện `UiCx::focus` đang chờ (`wanted`, đã lấy khỏi [`Keyboard`]) nếu widget đã
/// xuất hiện, và bỏ focus nếu widget đang focus không còn focus được (bị xóa thì `reconcile` đã bỏ; ở đây là
/// trường hợp vô hiệu, đổi cờ `focusable`, hoặc ra khỏi phạm vi). Cuộn tới widget đó không xin ở đây: `UiCx::focus` đã
/// báo `ScrollIntent::KeyboardFocus` lúc được gọi (thứ tự gọi API quyết định, xem `crate::widgets::scroll`), và yêu cầu
/// đó chỉ thực hiện nếu widget nhận được focus ở đây.
pub(crate) fn settle_focus(focus: &FocusIndex, runtime: &mut UiRuntime, wanted: Option<WidgetId>) {
    if let Some(wanted) = wanted
        && focus.contains(&wanted)
    {
        runtime.set_focus(Some(wanted));
    }
    if let Some(current) = runtime.focused().cloned()
        && !focus.contains(&current)
    {
        runtime.set_focus(None);
    }
}

/// Widget nhận focus khi modal `root` (chỉ số trong chỉ mục) mở. Khóa `key` chỉ được tra **trong hậu duệ của chính
/// modal đó** (không gồm nút `modal`: modal không bao giờ là đích focus ban đầu, dù `.focusable(true)`): widget cùng
/// khóa ở nền hay ở modal khác không bao giờ khớp. Trong cây con có thể có nhiều widget focus
/// được cùng khóa (repo chỉ cấm trùng giữa các con cùng cha); khi đó chọn khớp **nông nhất** (ít tổ tiên nhất), cùng
/// độ sâu thì khớp **sớm nhất** theo thứ tự cây. Không có khớp thì widget focus được đầu tiên trong cây con; `None`
/// nếu không có widget nào.
fn initial_focus_target<Msg>(
    index: &InputIndex<Msg>,
    root: usize,
    key: Option<&WidgetKey>,
) -> Option<WidgetId> {
    let subtree = &index.nodes[root + 1..index.nodes[root].end];
    key.and_then(|key| {
        subtree
            .iter()
            .filter(|node| {
                node.focusable
                    && matches!(node.id.path().last(), Some(Segment::Keyed(k)) if k == key)
            })
            // `min_by_key` trả phần tử đầu tiên khi nhiều phần tử cùng độ sâu nhỏ nhất.
            .min_by_key(|node| node.depth)
    })
    // Mặc định: widget đang thấy được trước, để modal không mở ra ở cuối một nội dung dài.
    .or_else(|| subtree.iter().find(|node| node.focusable && !node.empty))
    .or_else(|| subtree.iter().find(|node| node.focusable))
    .map(|node| node.id.clone())
}

/// Sau khi dựng khung, TRƯỚC [`settle_focus`]: đồng bộ ngăn xếp modal của runtime với cây mới (bảng "Vòng đời
/// `restore`" ở `changes/U-OVERLAY.md`).
///
/// **Tầng** = nền + mỗi modal đang mở, theo **thứ tự cây** ([`modal_layers`]); tầng cuối là tầng trên cùng
/// ([`focus_scope_root`]). **Ký ức** của một tầng = widget giữ focus lần cuối khi tầng đó ở trên cùng (tầng trên cùng:
/// chính focus hiện tại). Ngăn xếp chỉ lưu ký ức của các tầng dưới, dưới dạng `restore` của modal ngay trên: `restore`
/// của modal thứ k là ký ức của tầng k − 1 (modal dưới cùng: nền), tức đích trả focus khi modal đó đóng. Mỗi khung tính
/// lại từ đầu, không giữ gì theo chỉ số:
///
/// 1. đọc ký ức cũ từ ngăn xếp cũ, gắn với id của modal (nền: mục đầu; tầng trên cùng cũ: focus sau `reconcile`);
/// 2. modal đã đóng (không còn trong cây, hoặc trong `gone`: bị xoá hay đặt lại) mất tầng và ký ức; modal mới (kể cả mở
///    lại cùng id) có ký ức rỗng. Nhờ đó thay modal trong cùng khung kế thừa ký ức nền, và đổi thứ tự hai modal giữ ký
///    ức của từng modal;
/// 3. ký ức trỏ tới widget đã rời cây (không còn nút, hoặc trong `gone`) bị xoá ngay; widget vô hiệu hoặc có vùng rỗng
///    vẫn được nhớ và chỉ bị kiểm lúc trả;
/// 4. **tầng trên cùng đổi** (id khác, hoặc cùng id nhưng vừa mở): focus = ký ức của tầng trên cùng mới nếu nó nằm
///    trong phạm vi focus mới; không thì widget ban đầu của modal ([`initial_focus_target`]), hoặc `None` nếu tầng trên
///    cùng là nền. Tầng trên cùng không đổi thì focus không đổi.
///
/// Chi phí: O(số node) cho lượt quét [`modal_layers`], cộng tra tuyến tính trong ngăn xếp cũ và `gone` cho mỗi modal và
/// mỗi ký ức: O(số modal × (số modal cũ + |gone|) + (số modal + 1) × |gone|).
///
/// `UiCx::focus` đang chờ và các hạn chế còn lại do [`settle_focus`] áp sau đó.
///
/// Trả widget vừa nhận focus ở bước 4 (widget ban đầu khi modal mở, hay đích trả về khi modal đóng), `None` nếu focus
/// không đổi hay bị bỏ. Người gọi (`app::build_frame`) xin cuộn widget đó vào tầm nhìn (`ScrollIntent::ModalFocus`)
/// nếu nó **còn** giữ focus sau [`settle_focus`] (gộp U7: widget ban đầu nằm trong `ScrollView` của modal phải hiện ra).
pub(crate) fn settle_overlays<Msg>(
    index: &InputIndex<Msg>,
    runtime: &mut UiRuntime,
    gone: &[WidgetId],
) -> Option<WidgetId> {
    let old = std::mem::take(runtime.overlays_mut());
    let focus = runtime.focused().cloned();
    let mut entered = None;
    // Ký ức cũ của tầng nền và của modal thứ `k` trong ngăn xếp cũ (tầng trên cùng cũ: focus hiện tại).
    let old_base = old.first().map_or(&focus, |entry| &entry.restore);
    let old_memory = |k: usize| old.get(k + 1).map_or(&focus, |entry| &entry.restore);
    // Widget còn trong cây và không bị đặt lại: ký ức trỏ tới nó còn giá trị.
    let alive = |memory: &Option<WidgetId>| {
        memory
            .clone()
            .filter(|w| !gone.contains(w) && index.node(w).is_some())
    };
    // Tầng mới theo thứ tự cây: (chỉ số nút `modal`, vừa mở, ký ức).
    let layers: Vec<(usize, bool, Option<WidgetId>)> = modal_layers(&index.nodes)
        .map(|i| {
            let id = &index.nodes[i].id;
            let kept = old
                .iter()
                .position(|entry| &entry.modal == id)
                .filter(|_| !gone.contains(id));
            match kept {
                Some(k) => (i, false, alive(old_memory(k))),
                None => (i, true, None),
            }
        })
        .collect();
    let base = alive(old_base);
    let old_top = old.last().map(|entry| &entry.modal);
    let top_changed = match layers.last() {
        None => old_top.is_some(),
        Some(&(i, fresh, _)) => fresh || old_top != Some(&index.nodes[i].id),
    };
    if top_changed {
        let memory = layers.last().map_or(&base, |(_, _, memory)| memory);
        let target = memory
            .clone()
            .filter(|w| index.focus.contains(w))
            .or_else(|| {
                let &(i, _, _) = layers.last()?;
                let Behavior::Modal { initial_focus, .. } = &index.nodes[i].behavior else {
                    return None;
                };
                initial_focus_target(index, i, initial_focus.as_ref())
            });
        if runtime.set_focus(target.clone()) {
            entered = target;
        }
    }
    // `restore` của modal thứ k = ký ức của tầng k − 1 (nền cho k = 0).
    let below = std::iter::once(base).chain(layers.iter().map(|(_, _, memory)| memory.clone()));
    *runtime.overlays_mut() = layers
        .iter()
        .zip(below)
        .map(|(&(i, _, _), restore)| OverlayEntry {
            modal: index.nodes[i].id.clone(),
            restore,
        })
        .collect();
    entered
}

/// Đường đổi focus bằng chuột (nhấn widget focus được, kể cả `ScrollView` qua thanh cuộn): huỷ yêu cầu focus đang chờ
/// rồi đặt focus.
fn user_focus<Msg>(env: &mut Env<'_, Msg>, id: Option<WidgetId>) {
    env.input.keyboard.pending_focus.cancel();
    // Cuộn đang chờ do focus sinh ra cũng bị huỷ (bộ phân xử): nó dời widget vừa nhấn khỏi dưới con trỏ trước lần nhả.
    env.runtime.scroll_intent(ScrollIntent::PointerFocus);
    apply_focus(env.runtime, env.host, id);
}

/// Như `user_focus` nhưng cho đường bàn phím (Tab, thoát focus): xin cuộn widget mới focus vào tầm nhìn.
fn user_focus_visible<Msg>(env: &mut Env<'_, Msg>, id: Option<WidgetId>) {
    env.input.keyboard.pending_focus.cancel();
    env.input.tooltip.focused(id.clone());
    apply_focus_visible(&env.index.focus, env.runtime, env.host, id);
}

/// Hợp phím thoát focus: sang widget focus được kế tiếp ngoài cây con của widget hiện tại, hoặc bỏ focus.
fn escape_focus<Msg>(env: &mut Env<'_, Msg>) {
    let focus = &env.index.focus;
    let runtime = &*env.runtime;
    let active = |list: &WidgetId, row: &WidgetKey| is_active_row(runtime, list, row);
    let target = match runtime.focused() {
        None => focus.step(None, false, active),
        Some(current) => focus.skip_subtree(current, active),
    }
    .cloned();
    user_focus_visible(env, target);
}

/// Tab / Shift+Tab: widget kế tiếp (hoặc trước đó) trong phạm vi focus. Không có widget focus được thì focus
/// giữ nguyên, nhưng yêu cầu đang chờ vẫn bị huỷ (người dùng đã điều hướng).
fn tab_focus<Msg>(env: &mut Env<'_, Msg>, backwards: bool) {
    let runtime = &*env.runtime;
    let active = |list: &WidgetId, row: &WidgetKey| is_active_row(runtime, list, row);
    let focus = &env.index.focus;
    let next = focus.step(runtime.focused(), backwards, active).cloned();
    match next {
        Some(next) => user_focus_visible(env, Some(next)),
        None => env.input.keyboard.pending_focus.cancel(),
    }
}

// ---------------------------------------------------------------------------------------------
// Con trỏ
// ---------------------------------------------------------------------------------------------

fn set_pressed(runtime: &mut UiRuntime, id: &WidgetId, pressed: bool) -> bool {
    match runtime.state_mut(id) {
        Some(state) if state.pressed != pressed => {
            state.pressed = pressed;
            true
        }
        _ => false,
    }
}

/// Con trỏ vừa dời tới `position` trên một mục chọn được của menu đang focus: mục đó thành mục hoạt động và vòng focus nhường nền
/// hover, nên Enter luôn chọn đúng mục đang sáng. Chỉ khi con trỏ thật sự dời (menu mở hay cuộn dưới con trỏ đứng yên thì không)
/// và không có nút nào đang giữ. Danh sách thường không đổi gì: ở đó hover không phải chọn.
fn hover_menu_item<Msg>(env: &mut Env<'_, Msg>, position: Point) {
    let index = env.index;
    let Some(list) = focused_node(index, env.runtime)
        .filter(|node| matches!(node.behavior, Behavior::List(None)))
    else {
        return;
    };
    if env.runtime.capture().owner().is_some() {
        return;
    }
    let PointerTarget::Widget(row) = pointer_target(index, position) else {
        return;
    };
    let Behavior::ListEntry(facts) = &row.behavior else {
        return;
    };
    // Chỉ mục của `Menu` có chữ đầu.
    if facts.initial.is_none() || index.list_of(row).is_none_or(|of| of.id != list.id) {
        return;
    }
    let at = index.position(&row.id).map_or(0, |i| index.ordinals[i]);
    if set_active_row(env.runtime, &list.id, Some((at, facts.key.clone()))) {
        env.host.request_redraw();
    }
    show_focus_ring(env, false);
}

/// Đưa hover, trạng thái nhấn của chủ capture và hình con trỏ về khớp vị trí con trỏ lúc này. `true` nếu
/// có gì cần vẽ lại. Cũng gọi sau khi dựng lại khung (bố cục có thể đã trượt dưới con trỏ đứng yên), với
/// `with_pressed = false`: khi đó chỉ hover và hình con trỏ được làm mới, trạng thái nhấn giữ nguyên.
///
/// Thanh tab: **không** ghi tab hover ở đây (nó được ghi một lần mỗi khung, ngay trước khi vẽ: [`commit_hover`]);
/// chỉ xin vẽ lại khi tab dưới con trỏ khác tab hover của khung đã vẽ `frames`.
pub(crate) fn sync_pointer<Msg>(
    index: &InputIndex<Msg>,
    runtime: &mut UiRuntime,
    input: &mut InputState,
    host: &mut dyn UiHost,
    frames: &TabFrames,
    with_pressed: bool,
) -> bool {
    // Dưới dải thanh cuộn không có widget nào để hover (`pointer_target`): cùng quy tắc với nhấn và nhả.
    let under = match input.pointer.map(|p| pointer_target(index, p)) {
        Some(PointerTarget::Widget(node)) => Some(node),
        Some(PointerTarget::Scrollbar(_) | PointerTarget::None) | None => None,
    };
    // Không cấp phát khi hover không đổi (đa số `PointerMoved`): chỉ clone `WidgetId` khi thật sự đổi.
    let under_id = under.map(|node| &node.id);
    let mut changed = runtime.hovered() != under_id && runtime.set_hover(under_id.cloned());
    if let (Some(node), Some(p)) = (under, input.pointer)
        && let Some(frame) = frames.get(&node.id)
        && frame.tab_at(p).map(|t| t.index) != frame.hovered
    {
        changed = true;
    }
    // Mượn chủ capture từ chỉ mục (không phải từ runtime) để còn đổi trạng thái nhấn của runtime.
    let owner = runtime
        .capture()
        .owner()
        .and_then(|owner| index.node(owner));
    if let Some(owner) = owner.filter(|_| with_pressed) {
        // Đang kéo thanh cuộn thì ScrollView luôn "bị nhấn" (con trỏ có thể ở ngoài nó, hay trên con của nó).
        // Vạch đang kéo cũng vậy: ô ở `min` thì con trỏ rời vạch mà lần kéo vẫn còn.
        let dragging = input
            .scroll_drag
            .as_ref()
            .is_some_and(|drag| drag.owner == owner.id)
            || input.split.holds(&owner.id)
            || input
                .slider
                .as_ref()
                .is_some_and(|drag| drag.holds(&owner.id));
        let inside = dragging || under_id == Some(&owner.id);
        changed |= set_pressed(runtime, &owner.id, inside);
    }
    // Đang kéo thì hình con trỏ theo chủ capture, không theo thứ nằm dưới.
    let icon = match owner {
        Some(node) => node.cursor,
        None => under.map_or(CursorIcon::Default, |node| node.cursor),
    };
    if icon != input.cursor {
        input.cursor = icon;
        host.set_cursor(icon);
    }
    changed
}

fn sync_and_redraw<Msg>(env: &mut Env<'_, Msg>) {
    if sync_pointer(
        env.index,
        env.runtime,
        env.input,
        env.host,
        env.frames,
        true,
    ) {
        env.host.request_redraw();
    }
}

/// `PointerMoved` (`event`; vị trí đã lưu ở `sync_pointer_position`): kéo thanh cuộn nếu đang kéo, hover (theo
/// `pointer_target`: dải thanh cuộn che canvas bên dưới); chuyển trạng thái của canvas (cổng) rồi `PointerMoved` cục bộ
/// cho canvas giữ capture hoặc đang hover lúc giao.
pub(crate) fn pointer_moved<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    position: Point,
) -> Routed<Msg> {
    drag_scrollbar_to(env, position);
    let mut messages = split::drag_to(env, position);
    messages.extend(slider::drag_to(env, position));
    dock::drag_to(env, position);
    rich_text::drag_to(env, position);
    sync_and_redraw(env);
    Routed::messages(messages).with_canvas(CanvasInput::Pointer {
        event: event.clone(),
        to: PointerTo::Hover,
    })
}

/// `PointerLeft`: bỏ hover (canvas vừa hover nhận `PointerLeft` ở lần settle của cổng); capture giữ nguyên.
pub(crate) fn pointer_left<Msg: Clone>(env: &mut Env<'_, Msg>) -> Routed<Msg> {
    env.input.pointer = None;
    env.input.outside = true;
    sync_and_redraw(env);
    Routed::consumed()
}

/// `PointerButton` (`event`): nút chính được xử lý ở đây, nút giữa trên thanh tab ở [`middle_button`]; nút phụ mà
/// thanh tab không nhận được đưa (nút phải) qua menu ngữ cảnh ([`context_menu::pointer`]), rồi tới canvas có bộ nhận (chủ
/// capture hoặc dưới con trỏ), không có thì chuyển tiếp cho app. Lần
/// nhấn nút phụ không phải nút giữa là "nhấn nút khác": huỷ lần nhấn đang giữ trên thanh tab.
pub(crate) fn pointer_button<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    button: PointerButton,
    state: ButtonState,
    position: Point,
) -> Routed<Msg> {
    if button == PointerButton::Middle {
        let routed = middle_button(env, state, position);
        settle_tab_drag(env);
        return if untaken(&routed) {
            secondary_to_canvas(env, event, position)
        } else {
            routed
        };
    }
    if button != PointerButton::Primary {
        if state == ButtonState::Pressed {
            env.input.presses.cancel_all();
            settle_tab_drag(env);
        }
        if button == PointerButton::Secondary
            && let Some(routed) = context_menu::pointer(env, state, position)
        {
            return routed;
        }
        return secondary_to_canvas(env, event, position);
    }
    match state {
        ButtonState::Pressed => press(env, event, position),
        ButtonState::Released if env.input.outside => cancel_release(env),
        ButtonState::Released => release(env, event, position),
    }
}

/// Bỏ lần kéo tab mà lần nhấn của nó vừa bị huỷ, và xin khung để hình xem trước biến mất.
fn settle_tab_drag<Msg>(env: &mut Env<'_, Msg>) {
    if dock::settle(env.runtime, env.input) {
        env.host.request_redraw();
    }
}

/// Nút phụ (`event`) mà thanh tab không nhận, hay cuộn mà không widget nào trên đường leo nhận ([`scroll`]): tới canvas
/// có bộ nhận (chủ capture, không có capture thì đích `pointer_target`), không có thì chuyển tiếp cho app. Có canvas hay
/// không quyết định việc chuyển tiếp nên được xét ở đây; cổng tính lại đích lúc giao theo cùng quy tắc
/// (`PointerTo::Listening`).
fn secondary_to_canvas<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    position: Point,
) -> Routed<Msg> {
    match listening_canvas(env.index, env.runtime, position) {
        Some(_) => Routed::consumed().with_canvas(CanvasInput::Pointer {
            event: event.clone(),
            to: PointerTo::Listening(position),
        }),
        None => Routed::forward(),
    }
}

/// Thanh tab không nhận sự kiện (chuyển tiếp cho app, không đích, không thông điệp): còn được xét cho canvas.
fn untaken<Msg>(routed: &Routed<Msg>) -> bool {
    routed.forward && routed.target.is_none() && routed.messages.is_empty()
}

/// Hẹn giờ **nội bộ** của UI (hạn nhấp đúp của chuỗi nhấp, nhấp nháy của con trỏ, tự cuộn khi kéo tab): `Timer` của chúng không
/// bao giờ tới app. Giữ hai tập, nhiều nhất một hẹn tự cuộn (`tab_scroll`, do `dock::follow` giữ) và một hẹn của chú thích
/// (`tooltip`, do `tooltip::sync` giữ):
///
/// - `click`: hẹn nhấp đúp đang chờ (của chuỗi nhấp, `widget_state::canvas::ClickChain`);
/// - `cancelled`: hẹn nội bộ (nhấp đúp, nhấp nháy hay tự cuộn) đã xin huỷ mà host **không** xác nhận
///   ([`UiHost::cancel_timer`] trả `false`): theo hợp đồng của hàm đó, `Timer(id)` của chúng **sẽ** được giao đúng một lần.
///
/// [`UiTimers::cancel`] là **đường huỷ duy nhất** của mọi hẹn nội bộ (nhấp nháy: `UiApp::sync_blink`, mọi chuyển của
/// `CaretBlink::sync`, gồm đổi chủ, tắt, đổi chu kỳ, sửa chữ; nhấp đúp: chuỗi nhấp bị cắt và chuỗi của widget bị gỡ khi chốt
/// khung, `UiApp::rebuild`), và nó **luôn** ghi nhận kết quả. Không có trần hay LRU: `TimerId` không tái dùng trong một
/// engine (`Scheduler`), nên mỗi phần tử của `cancelled` là đúng một sự kiện còn chờ giao và rời tập khi sự kiện đó tới
/// ([`UiTimers::take_cancelled`]); kích thước tập bằng số sự kiện thật còn chờ (engine ghim: nhiều nhất một hẹn nhấp nháy
/// và một hẹn nhấp đúp mỗi lô hẹn đến hạn, `changes/U8b.md` r9-1). Chạy lại trên engine mới thì tất cả bị bỏ
/// ([`UiTimers::clear`]): id của engine mới đếm lại từ đầu.
#[derive(Debug, Default)]
pub(crate) struct UiTimers {
    click: HashSet<TimerId>,
    cancelled: HashSet<TimerId>,
    tab_scroll: Option<TimerId>,
    tooltip: Option<TimerId>,
}

impl UiTimers {
    /// Huỷ hẹn nội bộ `id` ở host và ghi nhận kết quả: host không xác nhận (hẹn đã bắn, `Timer(id)` còn chờ giao) thì nhớ
    /// `id` để sự kiện đó được tiêu thụ ([`UiTimers::take_cancelled`]), không tới app.
    pub(crate) fn cancel(&mut self, host: &mut dyn UiHost, id: TimerId) {
        if !host.cancel_timer(id) {
            self.cancelled.insert(id);
        }
    }

    /// Huỷ hẹn nhấp đúp `id` nếu nó còn chờ (qua [`UiTimers::cancel`]).
    pub(crate) fn cancel_click(&mut self, host: &mut dyn UiHost, id: TimerId) {
        if self.click.remove(&id) {
            self.cancel(host, id);
        }
    }

    /// Hẹn nhấp đúp `id` vừa được host cấp.
    pub(crate) fn arm_click(&mut self, id: TimerId) {
        self.click.insert(id);
    }

    /// `Timer(id)` là sự kiện muộn của một hẹn nội bộ đã huỷ: gỡ nó khỏi tập (mỗi hẹn bắn một lần).
    pub(crate) fn take_cancelled(&mut self, id: TimerId) -> bool {
        self.cancelled.remove(&id)
    }

    /// `Timer(id)` là hẹn nhấp đúp đang chờ: gỡ nó khỏi tập.
    pub(crate) fn take_click(&mut self, id: TimerId) -> bool {
        self.click.remove(&id)
    }

    /// Hẹn tự cuộn khi kéo tab: `Some(delay)` thì có đúng một hẹn đang chờ (hẹn cũ giữ nguyên hạn), `None` thì không có. Hết ngân
    /// sách hẹn giờ thì thôi, sự kiện kế tiếp thử lại.
    fn keep_tab_scroll(&mut self, host: &mut dyn UiHost, delay: Option<Duration>) {
        match (delay, self.tab_scroll) {
            (Some(delay), None) => self.tab_scroll = host.set_timer_after(delay).ok(),
            (None, Some(timer)) => {
                self.tab_scroll = None;
                self.cancel(host, timer);
            }
            (Some(_), Some(_)) | (None, None) => {}
        }
    }

    /// `Timer(id)` là hẹn tự cuộn đang chờ: gỡ nó.
    pub(crate) fn take_tab_scroll(&mut self, id: TimerId) -> bool {
        self.tab_scroll.take_if(|timer| *timer == id).is_some()
    }

    /// Hẹn của chú thích: `waiting` thì có đúng một hẹn đang chờ (`restart`: tính lại từ bây giờ), không thì không có. Hết ngân
    /// sách hẹn giờ thì thôi, sự kiện kế tiếp thử lại.
    fn keep_tooltip(&mut self, host: &mut dyn UiHost, waiting: bool, restart: bool) {
        if (restart || !waiting)
            && let Some(timer) = self.tooltip.take()
        {
            self.cancel(host, timer);
        }
        if waiting && self.tooltip.is_none() {
            self.tooltip = host.set_timer_after(tooltip::DELAY).ok();
        }
    }

    /// `Timer(id)` là hẹn của chú thích: gỡ nó.
    pub(crate) fn take_tooltip(&mut self, id: TimerId) -> bool {
        self.tooltip.take_if(|timer| *timer == id).is_some()
    }

    /// Chạy lại trên engine mới: mọi hẹn của engine cũ (đang chờ hay đã huỷ chưa giao) mất cùng nó.
    pub(crate) fn clear(&mut self) {
        self.click.clear();
        self.cancelled.clear();
        self.tab_scroll = None;
        self.tooltip = None;
    }

    /// Số hẹn nhấp đúp đang chờ.
    #[cfg(test)]
    pub(crate) fn click_len(&self) -> usize {
        self.click.len()
    }

    /// Hẹn nội bộ đã huỷ mà sự kiện còn chờ giao.
    #[cfg(test)]
    pub(crate) fn cancelled(&self) -> &HashSet<TimerId> {
        &self.cancelled
    }
}

/// [`ClickTimers`] ở host thật: hẹn giờ nội bộ của UI ([`UiTimers`]) đi cùng host.
struct HostClickTimers<'a> {
    host: &'a mut dyn UiHost,
    ui_timers: &'a mut UiTimers,
}

impl ClickTimers for HostClickTimers<'_> {
    fn cancel(&mut self, timer: TimerId) {
        self.ui_timers.cancel_click(&mut *self.host, timer);
    }

    fn arm(&mut self) -> Option<TimerId> {
        // Hết ngân sách hẹn giờ thì thôi: chuỗi về `Idle`, lần nhấn kế tiếp tính lại từ 1.
        let timer = self.host.set_timer_after(DOUBLE_CLICK).ok()?;
        self.ui_timers.arm_click(timer);
        Some(timer)
    }
}

/// Chỗ **duy nhất** áp một bước của chuỗi nhấp (máy trạng thái `Idle`/`Pressed`/`Completed` và bảng chuyển ở `ClickChain` của `widget_state::canvas`): đưa bước
/// cho `CanvasLife::click_step`, hàm này huỷ hẹn giờ của chuỗi cũ ở host **trước** khi hẹn giờ 500 ms mới khi một cú nhấp
/// hoàn tất (hẹn giờ cũ còn chiếm chỗ của ngân sách). Trả số đếm (`Press`: dự kiến; `Complete`: của cú nhấp vừa hoàn tất, `None`
/// nếu không phải cú nhấp). Widget bị đặt lại cùng id là đời mới, nên lần nhấn đầu trên nó là lần 1.
fn click_step<Msg>(env: &mut Env<'_, Msg>, step: ClickStep<'_>) -> Option<u32> {
    let mut timers = HostClickTimers {
        host: &mut *env.host,
        ui_timers: &mut *env.ui_timers,
    };
    env.runtime.canvas_life_mut().click_step(step, &mut timers)
}

fn press<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    position: Point,
) -> Routed<Msg> {
    let index = env.index;
    env.input.scroll_drag = None;
    env.input.text_drag = None;
    let mut changed = split::cancel(env.runtime, env.input);
    changed |= dock::cancel(env.runtime, env.input);
    env.input.slider = None;
    env.input.rich_drag = None;
    let mut messages = Vec::new();
    // Lần nhả trước bị mất (nhả ngoài cửa sổ): bỏ capture cũ trước khi bắt đầu cái mới.
    let stale = env.runtime.capture_mut().press_while_captured();
    if let Some(stale) = &stale {
        changed |= set_pressed(env.runtime, stale, false);
    }
    // Thanh cuộn vẽ đè lên nội dung nên được xét trước mọi widget bên dưới nó, kể cả thanh tab nằm trong `ScrollView`
    // (`pointer_target`, thứ tự vẽ ngược): nhấn trên thanh cuộn thì widget bên dưới không nhận lần nhấn này.
    let (scrollbar, hit) = match pointer_target(index, position) {
        PointerTarget::Scrollbar(node) => (Some(node), None),
        PointerTarget::Widget(node) => (None, Some(node)),
        PointerTarget::None => (None, None),
    };
    // Thanh tab: đích (loại vùng, khoá tab) đọc từ **khung đã vẽ**, không tính lại từ state (hover, độ lệch) có thể
    // đã đi trước hình trên màn hình. Nhấn nút chính là "nhấn nút khác" với lần nhấn giữa đang giữ (kể cả nhấn trên
    // thanh cuộn).
    let armed = hit.and_then(|node| match &node.behavior {
        Behavior::TabBar(_) => env
            .frames
            .get(&node.id)
            .and_then(|frame| frame.target_at(position))
            .map(|target| (node.id.clone(), target)),
        Behavior::Inert
        | Behavior::Button { .. }
        | Behavior::Checkbox { .. }
        | Behavior::Slider(_)
        | Behavior::RichText
        | Behavior::RadioGroup(_)
        | Behavior::Radio
        | Behavior::Modal { .. }
        | Behavior::Canvas(_)
        | Behavior::Scroll(_)
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::Splitter(_)
        | Behavior::TextInput { .. }
        | Behavior::TextArea { .. }
        | Behavior::List(_)
        | Behavior::ListEntry(_) => None,
    });
    env.input.presses.cancel(TabButton::Middle);
    env.input.presses.press(TabButton::Primary, armed);
    if let Some(owner) = scrollbar {
        return press_scrollbar(env, owner, position, changed);
    }
    match hit {
        None => {
            click_step(env, ClickStep::Cut);
        }
        Some(node) => {
            let mut clicks = None;
            // Chỉ widget tương tác (nút, widget focus được, canvas có bộ nhận) mới đếm nhấp; đích chỉ có hình con trỏ
            // thì cắt chuỗi nhấp. Lần nhấn chỉ ghi số đếm dự kiến: chuỗi chỉ tăng khi nhả hoàn tất cú nhấp (`release`).
            if node.interactive {
                // Hàng danh sách đếm khi cú nhấp hoàn tất (số đếm quyết định thông điệp lúc nhả); canvas, nút và thanh tab giữ
                // hợp đồng U-CANVAS: đếm theo lần nhấn (không thông điệp nào của nút hay thanh tab phụ thuộc số đếm).
                let on = match node.behavior {
                    Behavior::ListEntry(_) => CountOn::Complete,
                    _ => CountOn::Press,
                };
                clicks = click_step(env, ClickStep::Press(&life_of_node(node), on));
            } else {
                click_step(env, ClickStep::Cut);
            }
            // Một hàng danh sách không focus được: danh sách chứa nó nhận focus (`focus_owner`, chỗ duy nhất).
            if let Some(owner) = index.focus_owner(node) {
                user_focus(env, Some(owner.id.clone()));
            }
            // Hàng, kể cả khi nhấn widget trong ô của nó, thành mục hoạt động ngay lúc nhấn (như focus). Không cuộn: cuộn giữa lúc
            // nhấn và nhả làm hàng dời khỏi dưới con trỏ (`user_focus` đã huỷ yêu cầu cuộn do focus).
            let at = index.position(&node.id);
            if let Some((row, facts)) = at.and_then(|at| row_around(&index.nodes, at))
                && let Some(list) = index.list_of(row)
            {
                let first = env
                    .runtime
                    .virtual_state(&list.id)
                    .map_or(0, |state| state.rows.start);
                let slot = index.position(&row.id).map_or(0, |i| index.ordinals[i]);
                changed |= set_active_row(
                    env.runtime,
                    &list.id,
                    Some((first + slot, facts.key.clone())),
                );
            }
            // Vừa bỏ capture cũ nên `begin` không thể lỗi; nếu lỗi thì bỏ qua, không có gì để nhấn.
            if env.runtime.capture_mut().begin(node.id.clone()).is_ok() {
                changed |= set_pressed(env.runtime, &node.id, true);
                split::press(env, node, position);
                dock::press(env, node, position);
                messages = slider::press(env, node, position);
                rich_text::press(env, node, position, clicks);
            }
        }
    }
    changed |= sync_pointer(index, env.runtime, env.input, env.host, env.frames, true);
    if changed {
        env.host.request_redraw();
    }
    // Lần nhấn bắt lại đúng canvas vừa mất lần nhả: `next_transition` chỉ so chủ capture đã báo với chủ hiện tại (cùng
    // đời, không đổi) nên không thấy gì; xếp `CaptureLost` vào hàng thông báo mất trạng thái, nên cổng giao nó trước mọi
    // chuyển trạng thái khác và trước khi lần kéo mới bắt đầu.
    if let Some(stale) = stale
        && env.runtime.capture().owner() == Some(&stale)
    {
        let lives = env.runtime.canvas_life_mut();
        if let Some(lost) = lives.seen.capture.take_if(|life| life.id == stale) {
            lives.farewell(lost, CanvasEvent::CaptureLost);
        }
    }
    // Canvas: cổng giao chuyển trạng thái (capture cũ, focus) trước, rồi lần nhấn cho chủ capture lúc giao.
    Routed::messages(messages).with_canvas(CanvasInput::Pointer {
        event: event.clone(),
        to: PointerTo::Captor,
    })
}

/// Lần nhả nút chính khi con trỏ đang ở ngoài cửa sổ: hệ thống đã huỷ lần chạm (ui#136, [`crate::capture`]). Chỗ **duy
/// nhất** xử lý nó, trước mọi widget: huỷ thao tác đang giữ, không kích hoạt, không áp vị trí nhả. `seen.capture` của canvas
/// giữ nguyên nên cổng giao `CaptureLost` thay cho lần nhả.
fn cancel_release<Msg: Clone>(env: &mut Env<'_, Msg>) -> Routed<Msg> {
    let owner = env.runtime.capture_mut().released_outside();
    cancel_hold(env, owner.as_ref());
    // Lần nhả đã tới: không còn lần nhấn nào chờ nó.
    env.input.presses.release(TabButton::Primary);
    sync_and_redraw(env);
    if owner.is_some() {
        env.host.request_redraw();
    }
    Routed::consumed()
}

/// Bỏ mọi thao tác mà lần nhấn nút chính đang giữ, không phát gì: các lần kéo, trạng thái nhấn của `owner` (chủ capture vừa
/// bị huỷ), chuỗi nhấp và lần nhấn trên thanh tab. Giá trị và cỡ đã phát được giữ.
fn cancel_hold<Msg>(env: &mut Env<'_, Msg>, owner: Option<&WidgetId>) {
    env.input.scroll_drag = None;
    env.input.text_drag = None;
    env.input.slider = None;
    env.input.rich_drag = None;
    split::cancel(env.runtime, env.input);
    if let Some(owner) = owner {
        set_pressed(env.runtime, owner, false);
    }
    click_step(env, ClickStep::Cut);
    env.input.presses.cancel(TabButton::Primary);
    settle_tab_drag(env);
}

fn release<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    position: Point,
) -> Routed<Msg> {
    let index = env.index;
    env.input.scroll_drag = None;
    env.input.text_drag = None;
    let mut messages = split::release(env, position);
    messages.extend(slider::release(env, position));
    rich_text::release(env, position);
    let dropped = dock::release(env, position);
    let mut tab_press = env.input.presses.release(TabButton::Primary);
    if let Some(dropped) = dropped {
        // Lần thả tab không phải cú nhấp.
        tab_press = PressSlot::Idle;
        messages.extend(dropped);
    }
    let Some(owner) = env.runtime.capture().owner().cloned() else {
        // Lần nhả không còn chủ: không phải cú nhấp và không đụng chuỗi. Lần nhấn đang giữ không bao giờ mất chủ mà chuỗi
        // còn `Pressed` (mọi đường mất capture đều huỷ chuỗi: `settle_capture`, `window_focus_lost`, `retire`, lần nhấn mới).
        sync_and_redraw(env);
        return Routed::consumed();
    };
    // Đời nhận lần nhả: chủ capture (nếu là canvas) lúc nó nhả capture ở đây.
    let released = canvas_life_in(index, Some(&owner));
    env.runtime.capture_mut().release(&owner);
    // Người dùng tự nhả: không phải `CaptureLost`.
    env.runtime
        .canvas_life_mut()
        .seen
        .capture
        .take_if(|life| life.id == owner);
    set_pressed(env.runtime, &owner, false);
    // Click: nhả trên đúng chủ capture và vẫn ở trong nó, **ngoài dải thanh cuộn** (`pointer_target`: cùng quy tắc với
    // hover và nhấn; nhấn trên nút rồi rê vào dải thanh cuộn đè lên nút mà nhả thì không phải click).
    let clicked = match pointer_target(index, position) {
        PointerTarget::Widget(node) if node.id == owner => Some(node),
        PointerTarget::Widget(_) | PointerTarget::Scrollbar(_) | PointerTarget::None => None,
    };
    // Chuỗi nhấp: nhả trong đúng đích đã nhấn là cú nhấp hoàn tất (số đếm của nó); mọi cách khác huỷ lần nhấn.
    let completed = match clicked {
        Some(node) => click_step(env, ClickStep::Complete(&life_of_node(node))),
        None => {
            click_step(env, ClickStep::CancelPress);
            None
        }
    };
    let activated = match clicked {
        None => Vec::new(),
        Some(node) => match &node.behavior {
            Behavior::TabBar(bar) => tab_click(env, node, bar, position, tab_press),
            // Cú nhấp trên hàng danh sách: số đếm là của chuỗi đã hoàn tất trên chính hàng này (không có thì lần nhấn
            // đã bị huỷ giữa chừng: không phát gì).
            Behavior::ListEntry(facts) => match completed {
                Some(count) => list::click(facts, count),
                None => Vec::new(),
            },
            Behavior::Radio => radio_click(env, node),
            Behavior::Inert
            | Behavior::Button { .. }
            | Behavior::Checkbox { .. }
            | Behavior::Slider(_)
            | Behavior::RichText
            | Behavior::RadioGroup(_)
            | Behavior::Modal { .. }
            | Behavior::Canvas(_)
            | Behavior::Scroll(_)
            | Behavior::SplitPane(_)
            | Behavior::Dock(_)
            | Behavior::Splitter(_)
            | Behavior::TextInput { .. }
            | Behavior::TextArea { .. }
            | Behavior::List(_) => activation_messages(node),
        },
    };
    // Luôn vẽ lại: trạng thái nhấn vừa đổi (và độ lệch cuộn nếu vừa bấm nút cuộn của thanh tab).
    sync_pointer(index, env.runtime, env.input, env.host, env.frames, true);
    env.host.request_redraw();
    // Cổng: chuyển trạng thái, rồi thông điệp kích hoạt (nút, thanh tab), rồi lần nhả cho canvas vừa nhả capture, kể cả
    // khi con trỏ đã ra ngoài nó.
    messages.extend(activated);
    let routed = Routed::messages(messages);
    match released {
        Some(life) => routed.with_canvas(CanvasInput::Pointer {
            event: event.clone(),
            to: PointerTo::Released(life),
        }),
        None => routed,
    }
}

// ---------------------------------------------------------------------------------------------
// Thanh tab
// ---------------------------------------------------------------------------------------------

/// Độ lệch cuộn hiện hành (state) của thanh `id`; có thể đã đi trước khung đã vẽ (con lăn, nút cuộn).
fn scroll_offset(runtime: &UiRuntime, id: &WidgetId) -> f32 {
    runtime.state(id).map_or(0.0, |s| s.scroll_offset)
}

/// `p` nếu nó có thể chạm vùng con của một thanh tab; `None` khi `p` nằm trên thanh cuộn của một `ScrollView`
/// (`pointer_target`). Thanh cuộn vẽ **sau** mọi hậu duệ của `ScrollView` (U7), nên theo thứ tự vẽ ngược nó che thanh tab
/// bên trong: ở đó không tab nào được hover, nhấn, nhả, nhấn nút giữa hay cuộn dải, dù khung đã vẽ của thanh tab vẫn
/// có vùng dưới thanh cuộn (thanh tab vẫn được vẽ ở đó, dưới thanh cuộn).
fn tab_point<Msg>(index: &InputIndex<Msg>, p: Point) -> Option<Point> {
    (!matches!(pointer_target(index, p), PointerTarget::Scrollbar(_))).then_some(p)
}

/// Ngay **trước** khi vẽ một khung: tab hover của khung sắp vẽ (`WidgetState::hover_part` của thanh đang hover) là
/// tab có thân thấy được chứa con trỏ, trên hình học của chính khung đó (`TabFrame::compute`, cùng hàm mà vẽ dùng; thân
/// tab không phụ thuộc hover). Chỗ **duy nhất** ghi `hover_part`: `PointerMoved` chỉ xin khung ([`sync_pointer`]), nên
/// hover của khung đã vẽ không bao giờ đi trước hình trên màn hình.
pub(crate) fn commit_hover<Msg>(
    index: &InputIndex<Msg>,
    runtime: &mut UiRuntime,
    input: &InputState,
    theme: &Theme,
    scale: f32,
) {
    let part = runtime
        .hovered()
        .and_then(|id| index.node(id))
        .zip(input.pointer)
        .and_then(|(node, p)| match &node.behavior {
            Behavior::TabBar(bar) => {
                let p = tab_point(index, p)?;
                let scroll = scroll_offset(runtime, &node.id);
                TabFrame::compute(bar, node.rect, node.clip, scroll, None, theme, scale)
                    .tab_at(p)
                    .map(|t| t.index)
            }
            Behavior::Inert
            | Behavior::Button { .. }
            | Behavior::Checkbox { .. }
            | Behavior::Slider(_)
            | Behavior::RichText
            | Behavior::RadioGroup(_)
            | Behavior::Radio
            | Behavior::Modal { .. }
            | Behavior::Canvas(_)
            | Behavior::Scroll(_)
            | Behavior::SplitPane(_)
            | Behavior::Dock(_)
            | Behavior::Splitter(_)
            | Behavior::TextInput { .. }
            | Behavior::TextArea { .. }
            | Behavior::List(_)
            | Behavior::ListEntry(_) => None,
        });
    runtime.set_hover_part(part);
}

/// Áp kết quả của thanh tab: trả thông điệp phát ra; `Scroll` ghi độ lệch cuộn qua setter và xin khung nếu đổi.
fn apply_tab_response<Msg>(
    runtime: &mut UiRuntime,
    host: &mut dyn UiHost,
    id: &WidgetId,
    response: TabResponse<Msg>,
) -> Vec<Msg> {
    match response {
        TabResponse::Select { msg, .. } | TabResponse::Close { msg, .. } => vec![msg],
        TabResponse::Scroll(offset) => {
            if runtime.set_scroll_offset(id, offset) {
                host.request_redraw();
            }
            Vec::new()
        }
        TabResponse::Ignored => Vec::new(),
    }
}

/// Lần nhả nút chính trên thanh tab đang giữ capture (đã kiểm: nhả trên chính thanh đó): là cú nhấp khi và chỉ khi
/// lần nhấn còn `Armed` trên thanh này và khung đã vẽ lúc nhả còn vùng của đích (cùng loại, cùng khoá) chứa điểm nhả.
fn tab_click<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    bar: &TabBar<Msg>,
    position: Point,
    pressed: PressSlot,
) -> Vec<Msg> {
    let PressSlot::Armed { bar: id, target } = pressed else {
        return Vec::new();
    };
    let Some(frame) = env.frames.get(&node.id).filter(|_| id == node.id) else {
        return Vec::new();
    };
    // `release` đã kiểm `pointer_target(position)` là chính thanh này (ngoài dải thanh cuộn).
    let Some(hit) = frame.release_at(&target, position) else {
        return Vec::new();
    };
    // Khung và cây là của cùng một lần dựng; kiểm lại khoá cho chắc trước khi lấy thông điệp theo chỉ số.
    let same_tab = match (&target, hit) {
        (TabTarget::Tab(key), TabHit::Tab(i)) | (TabTarget::Close(key), TabHit::Close(i)) => {
            bar.tabs().get(i).is_some_and(|t| t.key == *key)
        }
        _ => true,
    };
    if !same_tab {
        return Vec::new();
    }
    // Nút cuộn: bước từ độ lệch **hiện hành** (hai cú nhấp trước một khung mới vẫn cộng dồn).
    let strip = frame.strip.rescrolled(scroll_offset(env.runtime, &node.id));
    let response = bar.respond(hit, &strip);
    apply_tab_response(env.runtime, env.host, &node.id, response)
}

/// Nút giữa (mục "Thanh tab" ở `//!`): trên thân một tab đóng được **của khung đã vẽ** thì thanh nhận cả lần nhấn lẫn
/// lần nhả và phát `on_close` khi nhả trên tab có **cùng khoá**; ở chỗ khác chuyển tiếp cho app như mọi nút phụ. Lần
/// nhả đi theo lần nhấn: lần nhấn thanh đã nhận (kể cả đã bị huỷ) thì lần nhả không bao giờ tới app.
fn middle_button<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    state: ButtonState,
    position: Point,
) -> Routed<Msg> {
    let index = env.index;
    // Thanh cuộn của một `ScrollView` vẽ đè lên thanh tab: dưới nó không có vùng tab nào (`pointer_target`).
    let bar_under = match pointer_target(index, position) {
        PointerTarget::Widget(node) if matches!(node.behavior, Behavior::TabBar(_)) => Some(node),
        PointerTarget::Widget(_) | PointerTarget::Scrollbar(_) | PointerTarget::None => None,
    };
    match state {
        ButtonState::Pressed => {
            let armed = bar_under.and_then(|node| {
                let key = env.frames.get(&node.id)?.middle_target(position)?;
                Some((node.id.clone(), TabTarget::Tab(key)))
            });
            let taken = armed.is_some();
            // Nhấn nút giữa là "nhấn nút khác" với lần nhấn nút chính đang giữ.
            env.input.presses.cancel(TabButton::Primary);
            env.input.presses.press(TabButton::Middle, armed);
            if taken {
                Routed::consumed()
            } else {
                Routed::forward()
            }
        }
        ButtonState::Released => match env.input.presses.release(TabButton::Middle) {
            PressSlot::Idle => Routed::forward(),
            PressSlot::Cancelled => Routed::consumed(),
            PressSlot::Armed { bar: id, target } => {
                let response = bar_under.filter(|node| node.id == id).and_then(|node| {
                    let Behavior::TabBar(bar) = &node.behavior else {
                        return None;
                    };
                    let TabTarget::Tab(key) = &target else {
                        return None;
                    };
                    match env.frames.get(&id)?.release_at(&target, position)? {
                        TabHit::Tab(i) => Some(bar.close_keyed(i, key)),
                        TabHit::Close(_) | TabHit::ScrollPrev | TabHit::ScrollNext => None,
                    }
                });
                let messages = response.map_or_else(Vec::new, |r| {
                    apply_tab_response(env.runtime, env.host, &id, r)
                });
                Routed::messages(messages)
            }
        },
    }
}

/// Sau khi dựng khung (trước khi vẽ): giữ bất biến "tab chọn nằm trong dải **đã vẽ**". Với mỗi thanh có tab chọn,
/// độ lệch thành `TabStrip::reveal(tab chọn)` trên hình học mới, **trừ khi** độ lệch hiện tại là lựa chọn của người
/// dùng: thanh đã được vẽ ở khung trước (`painted`), không mới và không bị reset ở lần dựng này (`fresh`), tab chọn
/// cùng khoá **và** cùng chỗ (chỉ số) với tab chọn của khung đã vẽ, và hoặc khung đã vẽ **không** cho thấy tab chọn
/// (người dùng đã cuộn nó ra), hoặc độ lệch đã đổi sau lần vẽ đó (con lăn, nút cuộn chưa kịp vẽ).
///
/// Vì vậy reset do tổ tiên đổi loại (state về 0), chèn/xoá tab trước tab chọn, thu hẹp thanh hay đổi clip không làm
/// tab chọn đang thấy biến khỏi dải (Codex tabs-r3 #4), còn độ lệch người dùng chọn được giữ. `reveal` idempotent nên
/// dựng lại không đổi gì thì độ lệch không đổi. O(số node + |fresh|·số thanh).
pub(crate) fn settle_tabs<Msg>(
    painted: &TabFrames,
    index: &InputIndex<Msg>,
    runtime: &mut UiRuntime,
    fresh: &[WidgetId],
    theme: &Theme,
    scale: f32,
) {
    for node in &index.nodes {
        let Behavior::TabBar(bar) = &node.behavior else {
            continue;
        };
        let Some(selected) = bar.selected_index() else {
            continue;
        };
        let scroll = scroll_offset(runtime, &node.id);
        let user_offset = !fresh.contains(&node.id)
            && painted.get(&node.id).is_some_and(|frame| {
                frame.selected_key.as_ref() == bar.selected_key()
                    && frame.selected == Some(selected)
                    && !(frame.selected_revealed
                        && frame.scroll_input.to_bits() == scroll.to_bits())
            });
        if user_offset {
            continue;
        }
        let strip = bar.strip(node.rect, scroll, theme, scale);
        runtime.set_scroll_offset(&node.id, strip.reveal(selected));
    }
}

/// Thông điệp phát ra khi kích hoạt widget (nhấp, phím, Esc của modal). Nguồn duy nhất của luật vô hiệu cho mọi
/// đường: widget vô hiệu không phát gì (nhưng vẫn chặn và vẫn nuốt phím, theo từng đường).
fn activation_messages<Msg: Clone>(node: &InputNode<Msg>) -> Vec<Msg> {
    if node.disabled {
        return Vec::new();
    }
    match &node.behavior {
        Behavior::Button { on_press } => on_press.iter().cloned().collect(),
        Behavior::Modal { on_dismiss, .. } => on_dismiss.iter().cloned().collect(),
        Behavior::Checkbox { on_toggle } => vec![on_toggle.clone()],
        // Nhấp vào thanh tab phụ thuộc vị trí (`tab_click`); phím đi qua `key_action`. `ScrollView` và canvas không
        // phát gì (canvas nhận lần nhấn qua bộ nhận của nó).
        // Ô nhập phát thông điệp qua `respond` (cổng giao), không qua kích hoạt. Danh sách: phím qua `list_key`, nhấp qua
        // `list::click` (cần số lần nhấp); không có thông điệp kích hoạt chung.
        // Nhóm chọn một cũng vậy: `radio_key`, `radio_click`.
        Behavior::TabBar(_)
        | Behavior::RadioGroup(_)
        | Behavior::Radio
        | Behavior::Slider(_)
        | Behavior::RichText
        | Behavior::Inert
        | Behavior::Canvas(_)
        | Behavior::List(_)
        | Behavior::ListEntry(_)
        | Behavior::Scroll(_)
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::Splitter(_)
        | Behavior::TextInput { .. }
        | Behavior::TextArea { .. } => Vec::new(),
    }
}

/// `FocusChanged(false)`: huỷ capture, bỏ trạng thái nhấn và chuỗi nhấp. Lần nhấn thanh tab đang giữ bị **huỷ**, không
/// bị quên: lần nhả tới sau (nếu có) bị nuốt vì app chưa từng thấy lần nhấn (Codex tabs-r3 #3).
pub(crate) fn window_focus_lost<Msg>(env: &mut Env<'_, Msg>) {
    let owner = env.runtime.capture_mut().window_focus_lost();
    cancel_hold(env, owner.as_ref());
    env.input.presses.cancel(TabButton::Middle);
    // Lần nhả của các phím đang giữ có thể không bao giờ tới; yêu cầu focus đang chờ cũng bị huỷ.
    env.input.keyboard.window_focus_lost();
}

/// Sau khi dựng khung: chủ capture phải còn trong chỉ mục, không bị vô hiệu và không có vùng rỗng, không
/// thì capture bị huỷ và trạng thái nhấn của nó bị xoá. Nếu không, nút bị vô hiệu (hay cuộn khỏi vùng nhìn) rồi
/// bật lại (hiện lại) cùng id (reconcile giữ state vì id và loại không đổi) vẫn phát thông điệp khi nhả nút
/// chuột đã nhấn từ trước. Vùng rỗng (kể cả bị cắt hoàn toàn) được coi như không còn tương tác được, cùng chính sách với focus
/// (mục "Widget có vùng rỗng" ở `//!`); cắt một phần thì capture giữ nguyên. Ngoại lệ: vạch của `split_pane` đã cuộn khuất
/// ([`InputNode::reachable`]) giữ capture.
pub(crate) fn settle_capture<Msg>(index: &InputIndex<Msg>, runtime: &mut UiRuntime) {
    let Some(owner) = runtime.capture().owner().cloned() else {
        return;
    };
    // Vạch đang kéo dời chính nó: ra khỏi vùng nhìn của vùng cuộn chứa nó thì lần kéo vẫn còn.
    let gone = |node: &InputNode<Msg>| {
        node.empty && !(node.reachable && matches!(node.behavior, Behavior::Splitter(_)))
    };
    // Chủ capture nằm ngoài phạm vi modal (modal vừa mở lúc đang nhấn) cũng bị huỷ: phần bên dưới không nhận nhả.
    if index
        .node(&owner)
        .is_none_or(|node| node.disabled || gone(node))
        || !index.in_scope(&owner)
    {
        runtime.capture_mut().release(&owner);
        set_pressed(runtime, &owner, false);
        // Lần nhấn đang giữ mất chủ: không còn cú nhấp để hoàn tất (hẹn giờ của chuỗi khác, nếu có, không bị đụng).
        runtime
            .canvas_life_mut()
            .click_lost(std::slice::from_ref(&owner));
    }
}

/// Sau mỗi lần vẽ (một khung mới được chốt, `frames` là khung vừa vẽ, `gone` là các widget bị gỡ hoặc reset ở lần dựng
/// của khung này, rỗng nếu không dựng lại): lần nhấn đang giữ trên một thanh tab bị **huỷ** ([`TabPresses::cancel`])
/// nếu thanh bị gỡ, bị reset, bị vô hiệu, có vùng rỗng hay ra ngoài phạm vi focus (modal mở phía trên nó), nếu khung
/// mới không còn vùng của đích (cùng loại, cùng khoá:
/// tab bị xoá hay cuộn khuất (trừ tab của `dock` đang được kéo: `dock::carries`), nút đóng thôi hiện, nút cuộn hết dùng được hay bị clip cắt), hoặc (nút chính) thanh không
/// còn giữ capture. Đã huỷ thì không kích hoạt nữa dù khung sau vùng hiện lại; lần nhả tương ứng bị nuốt. O(số tab thấy
/// được + |gone|).
pub(crate) fn frame_committed<Msg>(
    index: &InputIndex<Msg>,
    frames: &TabFrames,
    runtime: &UiRuntime,
    input: &mut InputState,
    gone: &[WidgetId],
) {
    for button in [TabButton::Primary, TabButton::Middle] {
        let usable = input.presses.armed(button).map(|(bar, target)| {
            !gone.contains(bar)
                && index.node(bar).is_some_and(|node| {
                    !node.disabled && !node.empty && matches!(node.behavior, Behavior::TabBar(_))
                })
                // Modal mở phía trên thanh: bẫy focus cắt lần nhấn, kể cả khi modal đóng trước lúc nhả.
                && index.in_scope(bar)
                && (frames.get(bar).is_some_and(|frame| frame.has(target))
                    || button == TabButton::Primary
                        && index.node(bar).is_some_and(|node| dock::carries(input, node)))
                && (button == TabButton::Middle || runtime.capture().owner() == Some(bar))
        });
        if usable == Some(false) {
            input.presses.cancel(button);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Danh sách
// ---------------------------------------------------------------------------------------------

/// Một phím của danh sách `node` đang focus: **chỗ duy nhất** đổi mục hoạt động bằng bàn phím và là nơi lần nhấn
/// (`key_action`) lẫn lần lặp (`route_key_repeat`) cùng đi qua. Tính hàng hoạt động ([`list::resolve_active`]) trên các hàng
/// của khung đã chốt (kể cả hàng đã cuộn khỏi khung: bàn phím đi qua cả danh sách), áp `list::respond`, ghi hàng hoạt động
/// mới qua setter (H5) và báo cho bộ phân xử cuộn **cùng nguồn với Tab**: `ScrollIntent::KeyboardFocus(danh sách)`, nên
/// `widgets::scroll::reveal` đưa hàng hoạt động (`list::active_row`) vào khung ở khung kế; danh sách không tự cuộn.
/// Trả thông điệp phát ra. Danh sách ảo đi qua cùng đường với nguồn hàng khác ([`with_rows`]).
///
/// Ngoại lệ: phím ↓ khi mục hoạt động của menu chưa có dấu gì ([`unseen_menu_item`]) thì đứng yên, chỉ làm vòng hiện ở nó.
fn list_navigate<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    key: ListKey,
) -> Vec<Msg> {
    let step = if key == ListKey::Down && unseen_menu_item(env, node) {
        ListStep::Active
    } else {
        ListStep::Key(key)
    };
    let Some(step) = with_rows(env.index, node, env.runtime, step) else {
        return Vec::new();
    };
    set_active_row(env.runtime, &node.id, Some((step.at, step.key)));
    env.runtime
        .scroll_intent(ScrollIntent::KeyboardFocus(node.id.clone()));
    env.host.request_redraw();
    step.messages
}

/// Mục hoạt động của `node` là mục menu mà người dùng chưa thấy là đang hoạt động: menu mở bằng con trỏ nên không có vòng, chưa
/// rê hay bấm gì, và mục không có nền chọn.
fn unseen_menu_item<Msg: Clone>(env: &Env<'_, Msg>, node: &InputNode<Msg>) -> bool {
    if env.focus_ring_always
        || !env.runtime.row_untouched()
        || !matches!(node.behavior, Behavior::List(None))
    {
        return false;
    }
    let Some(at) = env.index.position(&node.id) else {
        return false;
    };
    let rows = env.index.rows(at);
    let stored = env
        .runtime
        .state(&node.id)
        .and_then(|state| state.active_item.as_ref());
    // Chỉ mục của `Menu` có chữ đầu.
    list::resolve_active(&rows, stored)
        .is_some_and(|active| rows[active].initial.is_some() && !rows[active].is_selected())
}

/// Gõ `letter` khi danh sách `node` đang focus: mục hoạt động sang mục kế tiếp có nhãn bắt đầu bằng nó
/// ([`list::next_with_initial`]) và được cuộn vào khung như ở [`list_navigate`]. Chỉ mục của `Menu` có chữ đầu, nên ở danh sách
/// khác không có gì xảy ra.
fn list_jump<Msg: Clone>(env: &mut Env<'_, Msg>, node: &InputNode<Msg>, letter: char) {
    let index = env.index;
    let Some(at) = index.position(&node.id) else {
        return;
    };
    let rows = index.rows(at);
    let stored = env
        .runtime
        .state(&node.id)
        .and_then(|state| state.active_item.as_ref());
    let Some(next) = list::resolve_active(&rows, stored)
        .and_then(|active| list::next_with_initial(&rows, active, letter))
    else {
        return;
    };
    set_active_row(env.runtime, &node.id, Some((next, rows[next].key.clone())));
    env.runtime
        .scroll_intent(ScrollIntent::KeyboardFocus(node.id.clone()));
    env.host.request_redraw();
}

/// Việc hỏi các hàng của một danh sách.
#[derive(Debug, Clone, Copy)]
enum ListStep {
    /// Hàng hoạt động hiện tại.
    Active,
    /// Một phím trên hàng hoạt động.
    Key(ListKey),
}

/// Hàng hoạt động sau một [`ListStep`], và thông điệp phát ra.
struct ListOutcome<Msg> {
    at: usize,
    key: WidgetKey,
    messages: Vec<Msg>,
}

/// Làm `step` trên các hàng của danh sách `node`, bắt đầu từ hàng hoạt động đã lưu (`list::resolve_active`). Chỗ duy nhất
/// chọn nguồn hàng: các hàng là node của chỉ mục (`ListView`), hay closure của danh sách ảo (kể cả hàng không có node; số lời
/// gọi được cộng vào runtime). `None` khi danh sách rỗng.
fn with_rows<Msg: Clone>(
    index: &InputIndex<Msg>,
    node: &InputNode<Msg>,
    runtime: &mut UiRuntime,
    step: ListStep,
) -> Option<ListOutcome<Msg>> {
    fn run<Msg: Clone>(
        rows: &impl RowSource<Msg>,
        stored: Option<&WidgetKey>,
        step: ListStep,
    ) -> Option<ListOutcome<Msg>> {
        let active = list::resolve_active(rows, stored)?;
        let (at, messages) = match step {
            ListStep::Active => (active, Vec::new()),
            ListStep::Key(key) => {
                let outcome = list::respond(rows, active, key);
                (outcome.active, outcome.messages)
            }
        };
        let key = rows.key(at)?;
        Some(ListOutcome { at, key, messages })
    }

    let stored = runtime
        .state(&node.id)
        .and_then(|state| state.active_item.as_ref());
    if let Behavior::List(Some(spec)) = &node.behavior {
        let rows = VirtualRows::new(spec, runtime.virtual_state(&node.id));
        let outcome = run(&rows, stored, step);
        let calls = rows.calls();
        runtime.count_virtual_calls(calls);
        return outcome;
    }
    run(&index.rows(index.position(&node.id)?), stored, step)
}

/// Người dùng đặt hàng hoạt động (phím, nhấn, rê): [`store_active_row`] và ghi nhận việc đó (`UiRuntime::touch_row`).
fn set_active_row(runtime: &mut UiRuntime, id: &WidgetId, row: Option<(usize, WidgetKey)>) -> bool {
    runtime.touch_row();
    store_active_row(runtime, id, row)
}

/// Ghi hàng hoạt động (chỉ số, khoá) của danh sách `id`: khoá vào `WidgetState::active_item`, và chỉ số cho danh sách ảo (hàng
/// hoạt động của nó có thể không có node). `true` nếu khoá đổi.
fn store_active_row(
    runtime: &mut UiRuntime,
    id: &WidgetId,
    row: Option<(usize, WidgetKey)>,
) -> bool {
    let (at, key) = row.unzip();
    runtime.set_virtual_active(id, at);
    runtime.set_active_item(id, key)
}

/// Sau khi dựng chỉ mục của một khung: làm cho `WidgetState::active_item` của mọi danh sách **luôn trỏ vào một hàng đang
/// có** (`list::resolve_active`: khoá đã lưu nếu còn, không thì mục đang chọn đầu tiên, không thì hàng đầu tiên; rỗng thì
/// `None`). Đường ghi thứ ba (hai đường kia là thao tác của người dùng ở `press` và `list_navigate`) và là chỗ duy nhất
/// app thay đổi hàng hoạt động gián tiếp (mục bị xoá, nhóm thu, danh sách mới). Vẽ vòng focus và cuộn-vào-khung chỉ đọc
/// giá trị này. O(số hàng) mỗi khung; danh sách ảo: một lời gọi `key_of` khi hàng hoạt động không dời chỗ, không thì tìm khoá
/// (`VirtualRows`).
pub(crate) fn settle_active<Msg: Clone>(index: &InputIndex<Msg>, runtime: &mut UiRuntime) {
    for node in &index.nodes {
        if !matches!(node.behavior, Behavior::List(_)) {
            continue;
        }
        let active = with_rows(index, node, runtime, ListStep::Active);
        store_active_row(runtime, &node.id, active.map(|row| (row.at, row.key)));
    }
}

// ---------------------------------------------------------------------------------------------
// Cuộn
// ---------------------------------------------------------------------------------------------

/// Độ lệch cuộn mà runtime đang giữ cho `id` (0 nếu thiếu hoặc NaN; vô cực được kẹp ở nơi dùng).
fn stored_offset(runtime: &UiRuntime, id: &WidgetId) -> f32 {
    runtime
        .scroll_offset(id)
        .filter(|v| !v.is_nan())
        .unwrap_or(0.0)
}

/// Đặt độ lệch cuộn của `node` về `offset` (kẹp vào `[0, max_offset]`); có đổi thì xin một khung (layout lại,
/// không dựng lại `view`). `true` nếu có đổi.
fn scroll_to<Msg>(env: &mut Env<'_, Msg>, node: &InputNode<Msg>, offset: f32) -> bool {
    let Some(info) = node.scroll else {
        return false;
    };
    if offset.is_nan() {
        return false;
    }
    let max = info.max_offset;
    let from = stored_offset(env.runtime, &node.id).clamp(0.0, max);
    let to = offset.clamp(0.0, max);
    let changed = env.runtime.set_scroll_offset(&node.id, to);
    if changed {
        let end = env.runtime.end(&node.id).moved(from, to, max);
        env.runtime.set_end(&node.id, end);
        env.host.request_redraw();
    }
    changed
}

/// Sau một khung: thông điệp `Element::on_end_change` của các vùng cuộn mà "đang ở cuối" khác lần báo trước (hay chưa báo lần
/// nào), theo thứ tự cây, và ghi nhận là đã báo.
pub(crate) fn end_changes<Msg>(index: &InputIndex<Msg>, runtime: &mut UiRuntime) -> Vec<Msg> {
    let mut messages = Vec::new();
    for (at, report) in &index.end_reports {
        let id = &index.nodes[*at].id;
        let end = runtime.end(id);
        let reported = Some(!end.away);
        if end.reported != reported {
            runtime.set_end(id, EndState { reported, ..end });
            messages.push(report.call(!end.away));
        }
    }
    messages
}

/// Cuộn `node` thêm `delta` dp (dương: xuống cuối nội dung) từ độ lệch hiện tại đã kẹp. `true` nếu có đổi.
fn scroll_by<Msg>(env: &mut Env<'_, Msg>, node: &InputNode<Msg>, delta: f32) -> bool {
    let Some(info) = node.scroll else {
        return false;
    };
    let current = stored_offset(env.runtime, &node.id).clamp(0.0, info.max_offset);
    scroll_to(env, node, current + delta)
}

/// `Scroll` (`event`; con lăn, touchpad): leo lên các tổ tiên từ điểm bắt đầu do `pointer_target` quyết định (thanh cuộn
/// của một `ScrollView`: chính `ScrollView` đó; không thì nút trên cùng dưới con trỏ); widget trong cùng **còn cuộn được
/// theo sự kiện đó** nhận nó, đã tới đầu/cuối thì chuyển ra tổ tiên ngoài hơn; không ai nhận thì tới canvas có bộ nhận
/// đang giữ capture ([`secondary_to_canvas`]), không có thì chuyển tiếp cho app như trước. Bốn loại widget nhận:
///
/// - thanh tab (không vô hiệu): cuộn dải tab nếu `TabBar::wheel` cuộn được (hình học từ **khung đã vẽ**, độ lệch từ state:
///   các bước liên tiếp trước khung kế tiếp cộng dồn); thanh chưa được vẽ thì không nhận. Không phải nguồn của bộ phân
///   xử cuộn: nó không đổi `ScrollView` nào.
/// - `ScrollView`, `ScrollRow` (không vô hiệu): chỉ trục của nó. Sự kiện có cả hai trục thì mỗi trục có một người nhận riêng. Shift
///   cùng con lăn chỉ có `y` là cuộn ngang nếu có `ScrollRow` đang tràn trên đường leo. `Lines` nhân `typography.scroll_line_height`, `Points` dùng trực tiếp
///   (dp). Dấu theo engine/winit: `y` dương là nội dung dời xuống, `x` dương là dời sang phải (xem về đầu), nên độ lệch **giảm**.
/// - canvas có bộ nhận (không vô hiệu, U-CANVAS): luôn nhận (bộ nhận không báo được "đã chạm đầu mút"), nếu có canvas
///   nhận được theo quy tắc lúc giao (`PointerTo::Listening`: chủ capture là canvas có bộ nhận thì nó, không có capture
///   thì canvas này); `Scroll` tới bộ nhận ở toạ độ cục bộ qua cổng giao. Đường leo đi từ trong ra, nên canvas trong
///   `ScrollView` nhận con lăn trên nó trước `ScrollView` tổ tiên; trên dải thanh cuộn thì không (đường leo bắt đầu ở
///   chính `ScrollView`).
/// - `TextArea` (không vô hiệu): chỉ trục dọc, như `ScrollView` (biên từ khung đã chốt của ô); con lăn ngang đi tiếp lên
///   tổ tiên kể cả khi chữ `Wrap::None` còn tràn ngang (chữ của ô cuộn ngang theo con trỏ).
pub(crate) fn scroll<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    delta: ScrollDelta,
    position: Point,
) -> Routed<Msg> {
    let (dx, dy) = if let ScrollDelta::Lines { x, y } = delta {
        (x * env.scroll_line, y * env.scroll_line)
    } else if let ScrollDelta::Points { x, y } = delta {
        (x, y)
    } else {
        (0.0, 0.0)
    };
    // Độ đổi của độ lệch theo từng trục, chừng nào chưa ai nhận.
    let usable = |d: f32| Some(-d).filter(|change| change.is_finite() && *change != 0.0);
    let (mut across, mut down) = (usable(dx), usable(dy));
    let index = env.index;
    let lo = index.range().start;
    // Điểm bắt đầu leo theo `pointer_target` (cùng quy tắc che với hover, nhấn, nhả): trên thanh cuộn của một
    // `ScrollView` thì chính `ScrollView` đó (thanh vẽ đè lên mọi thứ bên dưới, kể cả `ScrollView` trong và thanh tab, nên
    // chúng không bao giờ được xét); ngoài dải thì nút trên cùng, không phải `Widget(node)`: `hit` leo lên nút bấm được
    // gần nhất và sẽ bỏ qua `ScrollView` không focus được nằm giữa (`the_wheel_reaches_a_scroll_view_inside_a_cursor_region`).
    let mut current = match pointer_target(index, position) {
        PointerTarget::Scrollbar(node) => index.by_id.get(&node.id).copied(),
        PointerTarget::Widget(_) | PointerTarget::None => index.top_at(position),
    };
    if env.input.modifiers.shift && across.is_none() && scrolls_sideways(index, current) {
        across = down.take();
    }
    let mut scrolled = false;
    while let Some(i) = current {
        let node = &index.nodes[i];
        // Một trục đã có vùng cuộn nhận thì trục còn lại chỉ tìm vùng cuộn.
        if !node.disabled && (!scrolled || matches!(node.behavior, Behavior::Scroll(_))) {
            match &node.behavior {
                Behavior::TabBar(bar) => {
                    if let Some(frame) = env.frames.get(&node.id) {
                        let strip = frame.strip.rescrolled(scroll_offset(env.runtime, &node.id));
                        if let TabResponse::Scroll(offset) = bar.wheel(&strip, delta) {
                            if env.runtime.set_scroll_offset(&node.id, offset) {
                                env.host.request_redraw();
                            }
                            // Dải tab vừa trượt dưới con trỏ đứng yên: khung kế tiếp tính lại tab hover theo vị trí
                            // của sự kiện (đã ghi ở `sync_pointer_position`).
                            sync_and_redraw(env);
                            return Routed::consumed();
                        }
                    }
                }
                Behavior::Scroll(axis) => {
                    let pending = match axis {
                        SplitAxis::Row => &mut across,
                        SplitAxis::Column => &mut down,
                    };
                    if let Some(info) = node.scroll
                        && let Some(change) = *pending
                    {
                        let offset =
                            stored_offset(env.runtime, &node.id).clamp(0.0, info.max_offset);
                        let can_scroll = if change > 0.0 {
                            offset < info.max_offset
                        } else {
                            offset > 0.0
                        };
                        if can_scroll {
                            env.runtime.scroll_intent(ScrollIntent::Wheel);
                            scroll_by(env, node, change);
                            *pending = None;
                            scrolled = true;
                            if across.is_none() && down.is_none() {
                                break;
                            }
                        }
                    }
                }
                Behavior::Canvas(canvas) => {
                    if canvas.listens() && listening_canvas(index, env.runtime, position).is_some()
                    {
                        return Routed::consumed().with_canvas(CanvasInput::Pointer {
                            event: event.clone(),
                            to: PointerTo::Listening(position),
                        });
                    }
                }
                // Ô nhiều dòng: con lăn **dọc** cuộn chữ của chính nó khi còn cuộn được theo hướng đó (biên từ khung đã
                // chốt; độ lệch từ state, nên các bước liên tiếp trước khung kế cộng dồn), chạm đầu/cuối thì leo tiếp.
                // Con lăn **ngang** không bao giờ được ô nhận, kể cả khi chữ `Wrap::None` còn tràn ngang: nó leo tiếp
                // lên tổ tiên (chữ của ô chỉ cuộn ngang theo con trỏ; cuộn ngang bằng con lăn là WP U-TEXT-HSCROLL).
                Behavior::TextArea { .. } => {
                    if let Some(change) = down
                        && let Some(frame) = env.area_frames.get(&node.id)
                    {
                        let max = frame.max_scroll_y();
                        let stored = env.runtime.state(&node.id).map_or(0.0, |s| s.text_scroll_y);
                        let offset = if stored.is_finite() { stored } else { 0.0 }.clamp(0.0, max);
                        let can_scroll = if change > 0.0 {
                            offset < max
                        } else {
                            offset > 0.0
                        };
                        if can_scroll {
                            let next = (offset + change).clamp(0.0, max);
                            if env.runtime.set_text_scroll_y(&node.id, next) {
                                env.host.request_redraw();
                            }
                            return Routed::consumed();
                        }
                    }
                }
                // Nút `modal` (scrim) không cuộn; nó là gốc của phạm vi nên lần leo dừng ở đó (U-OVERLAY).
                // Ô nhập không cuộn theo con lăn (chữ cuộn ngang theo con trỏ): đường leo đi tiếp lên `ScrollView`.
                Behavior::Inert
                | Behavior::SplitPane(_)
                | Behavior::Dock(_)
                | Behavior::Splitter(_)
                | Behavior::Button { .. }
                | Behavior::Checkbox { .. }
                | Behavior::Slider(_)
                | Behavior::RichText
                | Behavior::RadioGroup(_)
                | Behavior::Radio
                | Behavior::Modal { .. }
                | Behavior::List(_)
                | Behavior::ListEntry(_)
                | Behavior::TextInput { .. } => {}
            }
        }
        current = node.parent.filter(|&parent| parent >= lo);
    }
    if scrolled {
        // Nội dung vừa dời dưới con trỏ: vạch đang kéo đi theo con trỏ.
        let messages = split::drag_to(env, position);
        return Routed {
            messages,
            ..Routed::consumed()
        };
    }
    secondary_to_canvas(env, event, position)
}

/// Từ nút `from` leo lên có gặp vùng cuộn ngang nào đang tràn không (kể cả đã ở đầu mút): khi đó Shift cùng con lăn dọc là cuộn
/// ngang, và không đổi thành cuộn dọc lúc tới mép.
fn scrolls_sideways<Msg>(index: &InputIndex<Msg>, from: Option<usize>) -> bool {
    let lo = index.range().start;
    let up = |&at: &usize| index.nodes[at].parent.filter(|&parent| parent >= lo);
    std::iter::successors(from, up).any(|at| {
        let node = &index.nodes[at];
        let row = node.scroll.filter(|scroll| scroll.axis == SplitAxis::Row);
        !node.disabled && row.is_some_and(|scroll| scroll.max_offset > 0.0)
    })
}

/// Thứ nằm dưới con trỏ tại `p`, theo thứ tự **vẽ** (ngược): kết quả duy nhất mà hover, hình con trỏ, nhấn, nhả, nút
/// giữa và con lăn cùng dùng (không nơi nào khác gọi `InputIndex::hit` cho các việc này).
enum PointerTarget<'a, Msg> {
    /// Thanh cuộn của một `ScrollView` (không vô hiệu, có con trượt): vẽ sau mọi hậu duệ nên che mọi widget bên dưới
    /// trong dải. Không hover, không click, không đếm nhấp; nhấn bắt đầu kéo.
    Scrollbar(&'a InputNode<Msg>),
    /// Đích con trỏ ngoài thanh cuộn (`InputIndex::hit`), không vô hiệu.
    Widget(&'a InputNode<Msg>),
    /// Không có gì: chỗ trống, hoặc nút vô hiệu (chặn phần bên dưới nhưng không nhận gì).
    None,
}

/// Tính [`PointerTarget`] tại `p`: thanh cuộn thắng widget bên dưới nó (`scrollbar_at`), không thì đích con trỏ.
fn pointer_target<Msg>(index: &InputIndex<Msg>, p: Point) -> PointerTarget<'_, Msg> {
    if let Some(node) = scrollbar_at(index, p) {
        return PointerTarget::Scrollbar(node);
    }
    match index.hit(p) {
        Some(node) if !node.disabled => PointerTarget::Widget(node),
        Some(_) | None => PointerTarget::None,
    }
}

/// `ScrollView` có thanh cuộn nhận nhấn tại `p`. Thanh cuộn vẽ đè lên nội dung nên thắng mọi widget bên dưới, và
/// `paint` vẽ thanh của `ScrollView` ngoài **sau** thanh của hậu duệ nó: hai thanh chồng nhau thì thanh ngoài nằm trên
/// nên nhận trước (thứ tự vẽ ngược). Xét `ScrollView` tổ tiên của nút trên cùng tại `p`: con trượt (phần thật sự được
/// vẽ) chứa `p` của `ScrollView` ngoài nhất thắng; không có thì dải của `ScrollView` ngoài nhất. `ScrollView` vô hiệu
/// không nhận.
fn scrollbar_at<Msg>(index: &InputIndex<Msg>, p: Point) -> Option<&InputNode<Msg>> {
    let lo = index.range().start;
    let mut on_thumb = None;
    let mut on_track = None;
    let mut current = index.top_at(p);
    while let Some(i) = current {
        let node = &index.nodes[i];
        if !node.disabled
            && let Some(scroll) = node.scroll
            && let Some(thumb) = scroll.thumb
            && scroll.track.contains(p)
        {
            // Tổ tiên vẽ sau hậu duệ: gặp càng muộn (càng ngoài) càng ưu tiên.
            on_track = Some(node);
            if thumb.contains(p) {
                on_thumb = Some(node);
            }
        }
        current = node.parent.filter(|&parent| parent >= lo);
    }
    on_thumb.or(on_track)
}

/// Nhấn nút chính trên thanh cuộn của `node`: nhận focus nếu focus được, bắt đầu capture và kéo. Nhấn trên con
/// trượt **không** đổi độ lệch (đỉnh con trượt đã vẽ bị làm tròn nên suy ngược từ nó sẽ làm nội dung nhảy khi chuột
/// đứng yên); chỉ kéo mới đổi, theo độ dời của chuột kể từ điểm nhấn. Nhấn trên phần còn lại của dải thì con trượt
/// nhảy về giữa con trỏ (rồi kéo tiếp được). Không đếm nhấp và không phát thông điệp.
///
/// Thao tác trực tiếp: báo `ScrollIntent::ThumbPress` **trước** khi đổi focus và lấy điểm neo, nên mọi yêu cầu cuộn
/// đang chờ (Tab vừa xin cuộn, `scroll_into_view` chưa thực hiện) bị huỷ và không chạy sau khi điểm neo đã ghi (Codex u7-r4
/// #1), kể cả với `ScrollView` không focus được.
fn press_scrollbar<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    position: Point,
    mut changed: bool,
) -> Routed<Msg> {
    let index = env.index;
    click_step(env, ClickStep::Cut);
    env.runtime.scroll_intent(ScrollIntent::ThumbPress);
    if node.focusable {
        user_focus(env, Some(node.id.clone()));
    }
    if let Some(info) = node.scroll
        && let Some(thumb) = info.thumb
        && let Some(geometry) = DragGeometry::of(info)
        && env.runtime.capture_mut().begin(node.id.clone()).is_ok()
    {
        let at = info.axis.along(position);
        let half = info.axis.extent(thumb.size) / 2.0;
        let (anchor, anchor_offset) = if thumb.contains(position) {
            (
                at,
                stored_offset(env.runtime, &node.id).clamp(0.0, info.max_offset),
            )
        } else {
            // Con trượt nhảy về giữa con trỏ; điểm bắt là giữa con trượt sau khi kẹp trong dải.
            let top = thumb_top_for(info, at - half);
            let offset = top.map_or(0.0, |(_, offset)| offset);
            let centre =
                info.axis.along(info.track.origin) + top.map_or(0.0, |(top, _)| top) + half;
            scroll_to(env, node, offset);
            (centre, offset)
        };
        changed |= set_pressed(env.runtime, &node.id, true);
        env.input.scroll_drag = Some(ScrollDrag {
            owner: node.id.clone(),
            anchor,
            anchor_offset,
            last: at,
            written: stored_offset(env.runtime, &node.id),
            geometry,
        });
    }
    changed |= sync_pointer(index, env.runtime, env.input, env.host, env.frames, true);
    if changed {
        env.host.request_redraw();
    }
    Routed::consumed()
}

/// Đỉnh con trượt (kẹp trong dải, tính từ đỉnh dải) và độ lệch ứng với nó, khi đỉnh con trượt ở toạ độ `y` (dọc trục cuộn).
/// Chỉ dùng hành trình ([`ScrollInfo::travel`]), không dùng vị trí con trượt của khung (đã làm tròn). `None` nếu
/// không có con trượt hay `y` không hữu hạn.
fn thumb_top_for(info: ScrollInfo, y: f32) -> Option<(f32, f32)> {
    let span = info.travel;
    if !(info.thumb.is_some() && span > 0.0 && y.is_finite()) {
        return None;
    }
    let top = (y - info.axis.along(info.track.origin)).clamp(0.0, span);
    Some((top, top / span * info.max_offset))
}

/// `PointerMoved` khi đang kéo thanh cuộn: độ lệch = độ lệch ở điểm neo + độ dời dọc của con trỏ từ điểm neo / hành
/// trình của con trượt × `max_offset` (kẹp), với hành trình và `max_offset` **ghi lúc nhấn** (xem [`ScrollDrag`]: neo lại
/// khi hình học hay độ lệch runtime khác bản ghi). Lần kéo chỉ có hiệu lực khi capture còn thuộc `ScrollView` đó; capture
/// đã mất (cửa sổ mất focus, widget bị vô hiệu...) thì lần kéo bị bỏ. Lần rê còn hiệu lực là thao tác trực tiếp
/// (`ScrollIntent::ThumbDrag`): huỷ mọi yêu cầu cuộn đang chờ.
fn drag_scrollbar_to<Msg>(env: &mut Env<'_, Msg>, position: Point) {
    let index = env.index;
    let Some(drag) = &mut env.input.scroll_drag else {
        return;
    };
    if env.runtime.capture().owner() != Some(&drag.owner) {
        env.input.scroll_drag = None;
        return;
    }
    let Some(node) = index.node(&drag.owner) else {
        return;
    };
    let Behavior::Scroll(axis) = node.behavior else {
        return;
    };
    let y = axis.along(position);
    if !y.is_finite() {
        return;
    }
    env.runtime.scroll_intent(ScrollIntent::ThumbDrag);
    let last = std::mem::replace(&mut drag.last, y);
    let Some(current) = node.scroll.and_then(DragGeometry::of) else {
        // Không có con trượt (nội dung hết tràn): không làm gì; lần rê sau khi con trượt trở lại tự quyết neo lại.
        return;
    };
    let stored = stored_offset(env.runtime, &node.id);
    if !(drag.geometry.same_inputs(current) && stored == drag.written) {
        drag.anchor = last;
        drag.anchor_offset = stored.clamp(0.0, current.max_offset);
        drag.geometry = current;
    }
    let geometry = drag.geometry;
    let target = drag.anchor_offset + (y - drag.anchor) / geometry.span * geometry.max_offset;
    scroll_to(env, node, target);
    let written = stored_offset(env.runtime, &node.id);
    if let Some(drag) = &mut env.input.scroll_drag {
        drag.written = written;
    }
}

/// Hai mũi tên cuộn theo `axis`: về đầu, về cuối.
fn scroll_arrows(axis: SplitAxis) -> (NamedKey, NamedKey) {
    match axis {
        SplitAxis::Row => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
        SplitAxis::Column => (NamedKey::ArrowUp, NamedKey::ArrowDown),
    }
}

/// Phím `key` trên nhóm chọn một `node` đang focus: thông điệp chọn mục nó tới, và mục đó được xin cuộn vào tầm nhìn khi nhóm nằm
/// trong vùng cuộn. Không phát gì khi mục đó đang được chọn.
fn radio_key<Msg>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    spec: &RadioSpec<Msg>,
    key: RadioKey,
) -> Vec<Msg> {
    let index = env.index;
    let selected = env.input.radio_sent.get(&node.id).or(spec.selected);
    let target = spec.target(selected, key);
    let Some((at, message)) = target.and_then(|at| Some((at, spec.select(selected, at)?))) else {
        return Vec::new();
    };
    env.input.radio_sent.set(&node.id, at);
    let up = |node: &&InputNode<Msg>| node.parent.map(|parent| &index.nodes[parent]);
    if std::iter::successors(Some(node), up).any(|node| node.scroll.is_some())
        && let Some(group) = index.position(&node.id)
        && let Some(option) = index.nodes[group + 1..node.end]
            .iter()
            .filter(|child| child.parent == Some(group))
            .nth(at)
    {
        env.runtime
            .scroll_intent(ScrollIntent::ScrollIntoView(option.id.clone()));
    }
    vec![message]
}

/// Cú nhấp trên mục `node`: thông điệp chọn nó, nếu nó chưa được chọn.
fn radio_click<Msg: Clone>(env: &mut Env<'_, Msg>, node: &InputNode<Msg>) -> Vec<Msg> {
    let index = env.index;
    let at = index.position(&node.id).map(|i| index.ordinals[i]);
    let Some(((group, spec), at)) = index.radio_group_of(node).zip(at) else {
        return Vec::new();
    };
    let selected = env.input.radio_sent.get(&group.id).or(spec.selected);
    let Some(message) = spec.select(selected, at) else {
        return Vec::new();
    };
    env.input.radio_sent.set(&group.id, at);
    vec![message]
}

/// Phím cuộn của `ScrollView` (hay `ScrollRow`) `node`: mũi tên dọc trục cuộn một dòng, PageUp/PageDown gần một vùng nhìn (trừ một dòng
/// chồng lấn, ít nhất một dòng), Home/End về đầu/cuối. Phím khác không làm gì.
fn scroll_key<Msg>(env: &mut Env<'_, Msg>, node: &InputNode<Msg>, key: &Key) {
    let Some(info) = node.scroll else {
        return;
    };
    let (back, forward) = scroll_arrows(info.axis);
    env.input.scrolled_by_key = true;
    let line = env.scroll_line.max(0.0);
    let page = (info.axis.extent(info.track.size) - line).max(line);
    let current = stored_offset(env.runtime, &node.id).clamp(0.0, info.max_offset);
    let target = match key {
        Key::Named(key) if *key == back => current - line,
        Key::Named(key) if *key == forward => current + line,
        Key::Named(NamedKey::PageUp) => current - page,
        Key::Named(NamedKey::PageDown) => current + page,
        Key::Named(NamedKey::Home) => 0.0,
        Key::Named(NamedKey::End) => info.max_offset,
        _ => return,
    };
    env.runtime.scroll_intent(ScrollIntent::Key);
    scroll_to(env, node, target);
}

// ---------------------------------------------------------------------------------------------
// Phím và văn bản
// ---------------------------------------------------------------------------------------------

/// Không kèm Ctrl/Alt/Logo (Shift được phép).
fn is_plain(modifiers: Modifiers) -> bool {
    !modifiers.ctrl && !modifiers.alt && !modifiers.logo
}

/// Widget này có cách xử lý riêng cho phím đó không (để nuốt, không chuyển tiếp cho app).
fn handles_key<Msg: Clone>(node: &InputNode<Msg>, key: &Key, modifiers: Modifiers) -> bool {
    match &node.behavior {
        Behavior::Button { .. } => {
            is_plain(modifiers)
                && match key {
                    Key::Named(NamedKey::Enter | NamedKey::Space) => true,
                    Key::Named(NamedKey::ArrowDown) => node.down_activates,
                    _ => false,
                }
        }
        Behavior::Checkbox { .. } => {
            matches!(key, Key::Named(NamedKey::Space)) && is_plain(modifiers)
        }
        Behavior::RadioGroup(_) => RadioKey::of(key).is_some() && is_plain(modifiers),
        Behavior::Slider(spec) => spec.after(spec.value(), key).is_some() && is_plain(modifiers),
        Behavior::Scroll(axis) => {
            let (back, forward) = scroll_arrows(*axis);
            is_plain(modifiers)
                && match key {
                    Key::Named(
                        NamedKey::PageUp | NamedKey::PageDown | NamedKey::Home | NamedKey::End,
                    ) => true,
                    Key::Named(key) => *key == back || *key == forward,
                    _ => false,
                }
        }
        Behavior::TabBar(bar) => !matches!(bar.key(key, &modifiers), TabResponse::Ignored),
        Behavior::Splitter(axis) => split::key_step(*axis, key).is_some() && is_plain(modifiers),
        Behavior::List(_) => list::list_key(key, &modifiers).is_some(),
        // Esc của modal là bước 1.6 (sau widget đang focus), không phải hành động riêng của nút `modal`.
        // Canvas không tự xử lý phím: phím tới nó được chuyển tiếp rồi giao cho bộ nhận qua cổng (`take_canvas_input`).
        // Ô nhập cũng vậy: mọi phím tới nó được chuyển tiếp rồi giao qua cổng (mục "Ô nhập văn bản").
        // Chữ nhiều kiểu: `rich_text::key`, xét trước hàm này.
        Behavior::Modal { .. }
        | Behavior::Inert
        | Behavior::RichText
        | Behavior::Radio
        | Behavior::Canvas(_)
        | Behavior::ListEntry(_)
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::TextInput { .. }
        | Behavior::TextArea { .. } => false,
    }
}

/// Widget có chuyển tiếp cho app phím/chữ/IME mà nó không tự xử lý không? Chỉ widget "app đóng vai" (không có
/// hành vi riêng, nhưng focus được) mới chuyển tiếp. Widget có hành vi riêng (nút) nuốt: nếu không thì
/// Space kích hoạt nút sẽ để lại `TextInput(" ")` tới app, và chữ gõ khi nút đang focus sẽ tới app mà app
/// không biết đích. Không có nhánh `_`: widget mới phải chọn.
fn forwards_unhandled<Msg>(node: &InputNode<Msg>) -> bool {
    match &node.behavior {
        // Canvas: "chuyển tiếp" tới chính nó, `take_canvas_input` đổi thành sự kiện chờ giao cho canvas.
        // Ô nhập: như canvas, "chuyển tiếp" tới chính nó rồi được giao qua cổng.
        Behavior::Inert
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::Canvas(_)
        | Behavior::TextInput { .. }
        | Behavior::TextArea { .. } => true,
        // Nút `modal` không focus được nên không bao giờ là đích của phím; chọn `false` cho đủ nhánh.
        Behavior::Button { .. }
        | Behavior::Checkbox { .. }
        | Behavior::Slider(_)
        | Behavior::RichText
        | Behavior::RadioGroup(_)
        | Behavior::Radio
        | Behavior::Modal { .. }
        | Behavior::Scroll(_)
        | Behavior::Splitter(_)
        | Behavior::List(_)
        | Behavior::ListEntry(_)
        | Behavior::TabBar(_) => false,
    }
}

/// Hành động mặc định của widget cho một lần nhấn phím (không lặp): `Some(thông điệp)` nếu widget đã xử lý (có
/// thể rỗng). Lần lặp không bao giờ tới đây (nó theo bảng đường phím), nên không kích hoạt lại.
fn key_action<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    key: &Key,
    modifiers: Modifiers,
) -> Option<Vec<Msg>> {
    if matches!(node.behavior, Behavior::List(None))
        && let Some(letter) = list::typed_letter(key, &modifiers)
    {
        show_focus_ring(env, true);
        list_jump(env, node, letter);
        return Some(Vec::new());
    }
    // Không đụng vòng focus: như phím tắt trong ô nhập.
    if matches!(node.behavior, Behavior::RichText) && rich_text::key(env, node, key, modifiers) {
        return Some(Vec::new());
    }
    if !handles_key(node, key, modifiers) {
        return None;
    }
    show_focus_ring(env, true);
    Some(match &node.behavior {
        Behavior::TabBar(bar) => match bar.key(key, &modifiers) {
            TabResponse::Select { msg, .. } | TabResponse::Close { msg, .. } => vec![msg],
            TabResponse::Scroll(_) | TabResponse::Ignored => Vec::new(),
        },
        Behavior::Scroll(_) => {
            scroll_key(env, node, key);
            Vec::new()
        }
        Behavior::Splitter(_) => split::key(env, node, key),
        Behavior::List(_) => list::list_key(key, &modifiers)
            .map(|list_key| list_navigate(env, node, list_key))
            .unwrap_or_default(),
        Behavior::RadioGroup(spec) => RadioKey::of(key)
            .map(|key| radio_key(env, node, spec, key))
            .unwrap_or_default(),
        Behavior::Slider(spec) => slider::key(env, node, spec, key),
        Behavior::Button { .. }
        | Behavior::Checkbox { .. }
        | Behavior::Radio
        | Behavior::RichText
        | Behavior::Modal { .. }
        | Behavior::Inert
        | Behavior::ListEntry(_)
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::Canvas(_)
        | Behavior::TextInput { .. }
        | Behavior::TextArea { .. } => activation_messages(node),
    })
}

fn focused_node<'a, Msg>(
    index: &'a InputIndex<Msg>,
    runtime: &UiRuntime,
) -> Option<&'a InputNode<Msg>> {
    runtime.focused().and_then(|id| index.node(id))
}

/// `Ui::on_key` đã dùng lần nhấn hay lần lặp (bước 1.1, 2): đích là app. Lần nhấn ghi mục [`KeyDest::App`]
/// (lần lặp và lần nhả của nó bị nuốt), lần lặp giữ mục cũ; chữ đi kèm bị bỏ.
pub(crate) fn key_handled_by_app<Msg>(
    env: &mut Env<'_, Msg>,
    key: &Key,
    physical: PhysicalKey,
    modifiers: Modifiers,
    repeat: bool,
) {
    let keyboard = &mut env.input.keyboard;
    if repeat {
        keyboard.repeated(physical, key, modifiers, KeyDest::App);
    } else {
        keyboard.pressed(physical, key, modifiers, KeyDest::App);
    }
}

/// Phím được nhấn hoặc lặp, sau khi `Ui::on_key` trả `Continue`. Lần nhấn: các bước 1.2 đến 1.5, đích được ghi
/// vào bảng đường phím (khóa: phím vật lý `physical`). Lần lặp: đi tới đích đã ghi của lần nhấn cùng phím vật
/// lý (bước 2), không xét focus.
pub(crate) fn key_pressed<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    key: &Key,
    physical: PhysicalKey,
    modifiers: Modifiers,
    repeat: bool,
) -> Routed<Msg> {
    if reveals_focus(env, key, modifiers) {
        show_focus_ring(env, true);
    }
    if repeat {
        let dest = env.input.keyboard.route_of(physical, key);
        let routed = route_key_repeat(env, key, modifiers, &dest);
        env.input.keyboard.repeated(physical, key, modifiers, dest);
        routed
    } else {
        let (dest, routed) = route_key_press(env, key, modifiers);
        env.input.keyboard.pressed(physical, key, modifiers, dest);
        routed
    }
}

/// Bước 1.2 đến 1.5 cho một lần nhấn: đích (để ghi vào bảng) và kết quả.
fn route_key_press<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    key: &Key,
    modifiers: Modifiers,
) -> (KeyDest, Routed<Msg>) {
    let index = env.index;
    // 1.2: hợp phím thoát focus.
    if escape_chord(env, key, modifiers) {
        escape_focus(env);
        return (KeyDest::Navigation, Routed::consumed());
    }
    let focused = focused_node(index, env.runtime);
    // Phím mở menu ngữ cảnh, khi có phần tử đăng ký.
    if let Some(node) = focused
        && context_menu::is_key(key, modifiers)
        && let Some(message) = context_menu::key(env, node)
    {
        return (
            KeyDest::Widget(node.id.clone()),
            Routed::messages(vec![message]),
        );
    }
    // 1.3: widget đang focus nhận phím nó giữ, và mọi phím không phải phím điều hướng.
    if let Some(node) = focused
        && (node.capture.holds(key) || !KeyCapture::is_navigation(key))
    {
        let id = node.id.clone();
        return match key_action(env, node, key, modifiers) {
            Some(messages) => (KeyDest::Widget(id), Routed::messages(messages)),
            None if forwards_unhandled(node) && ready_for_keys(env.runtime, node) => {
                (KeyDest::Forward(id.clone()), Routed::forward_to_focused(id))
            }
            None => (KeyDest::Widget(id), Routed::consumed()),
        };
    }
    // 1.4: Tab / Shift+Tab.
    if is_tab(key, modifiers) {
        tab_focus(env, modifiers.shift);
        return (KeyDest::Navigation, Routed::consumed());
    }
    // 1.5, thanh tab của `dock`: dời tab đang chọn.
    if let Some(node) = focused
        && let Some(messages) = dock::key(env, node, key, modifiers)
    {
        show_focus_ring(env, true);
        return (KeyDest::Widget(node.id.clone()), Routed::messages(messages));
    }
    // 1.5: hành động mặc định của widget đang focus (nút: Enter).
    if let Some(node) = focused
        && let Some(messages) = key_action(env, node, key, modifiers)
    {
        return (KeyDest::Widget(node.id.clone()), Routed::messages(messages));
    }
    // 1.6: Esc không ai dùng thì đóng modal trên cùng; bị nuốt kể cả khi modal không có `on_dismiss`, để Esc không
    // lọt xuống phần bên dưới.
    if is_escape(key, modifiers)
        && let Some(modal) = index.top_modal()
    {
        return (
            KeyDest::Widget(modal.id.clone()),
            Routed::messages(activation_messages(modal)),
        );
    }
    (KeyDest::Nobody, Routed::consumed())
}

/// **Vị từ duy nhất** của ràng buộc phạm vi trên đường phím (bảng "Đường giao sự kiện × trạng thái modal" ở
/// `changes/U-OVERLAY.md`): đích `target` của một phím đang giữ (chuyển tiếp, hoặc widget: `ScrollView` cuộn tiếp khi
/// giữ phím, U7) còn nhận được lần lặp, chữ đi kèm và lần nhả khi và chỉ khi nó có trong chỉ mục của khung đã chốt và
/// nằm trong phạm vi focus hiện tại (cây con của modal trên cùng, cả cây nếu không có modal). Dùng ở hai chỗ: khi chốt
/// khung (`Keyboard::frame_committed`, quên vĩnh viễn) và lúc giao ([`route_key_repeat`], [`key_released`],
/// [`text_input`]).
pub(crate) fn key_target_in_scope<Msg>(index: &InputIndex<Msg>, target: &WidgetId) -> bool {
    index.in_scope(target)
}

/// Chuyển tiếp tới `target` nếu nó còn trong phạm vi ([`key_target_in_scope`]), không thì nuốt.
fn forward_in_scope<Msg>(index: &InputIndex<Msg>, target: &WidgetId) -> Routed<Msg> {
    if key_target_in_scope(index, target) {
        Routed::forward_to(target.clone())
    } else {
        Routed::consumed()
    }
}

/// Bước 2 cho một lần lặp có đích `dest` (tra từ bảng): chuyển tiếp tới đúng widget đã nhận lần nhấn nếu nó còn
/// trong phạm vi focus, điều hướng lại (trong phạm vi hiện tại) nếu lần nhấn đã điều hướng, cuộn tiếp nếu đích là
/// `ScrollView` đã dùng lần nhấn (ngoại lệ ở mục "Lần lặp" của `//!`: chỉ khi nó còn trong chỉ mục, trong phạm vi focus,
/// không vô hiệu, không có vùng rỗng và dùng phím đó), còn lại nuốt (không kích
/// hoạt lại nút).
fn route_key_repeat<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    key: &Key,
    modifiers: Modifiers,
    dest: &KeyDest,
) -> Routed<Msg> {
    match dest {
        KeyDest::Forward(target) => forward_in_scope(env.index, target),
        KeyDest::Navigation => {
            if escape_chord(env, key, modifiers) {
                escape_focus(env);
            } else if is_tab(key, modifiers) {
                tab_focus(env, modifiers.shift);
            }
            Routed::consumed()
        }
        KeyDest::Widget(target) => {
            // Giữ mũi tên/PageDown trên `ScrollView` thì cuộn tiếp (nút thì lần lặp bị nuốt). Đích được tra trong chỉ
            // mục của khung đã chốt và phải còn nhận input: ngoài phạm vi focus (modal mở phía trên nó, cùng vị từ với
            // đích chuyển tiếp), vô hiệu hay vùng rỗng (bị ẩn/cắt hết) thì dừng.
            let index = env.index;
            if key_target_in_scope(index, target)
                && let Some(node) = index.node(target)
                && !node.disabled
                && node.reachable
            {
                match &node.behavior {
                    Behavior::Scroll(_) if handles_key(node, key, modifiers) => {
                        scroll_key(env, node, key)
                    }
                    // Giữ mũi tên trên vạch của `split_pane` thì dời tiếp; tới mép thì thôi phát.
                    Behavior::Splitter(_) if handles_key(node, key, modifiers) => {
                        return Routed::messages(split::key(env, node, key));
                    }
                    // Giữ mũi tên trong nhóm chọn một thì chọn tiếp; Space không lặp.
                    Behavior::RadioGroup(spec) if handles_key(node, key, modifiers) => {
                        let arrow = RadioKey::of(key).filter(|&key| key != RadioKey::Check);
                        if let Some(arrow) = arrow {
                            return Routed::messages(radio_key(env, node, spec, arrow));
                        }
                    }
                    Behavior::Slider(spec) if handles_key(node, key, modifiers) => {
                        return Routed::messages(slider::key(env, node, spec, key));
                    }
                    // Giữ ↑/↓/Home/End trên danh sách thì dời mục hoạt động tiếp (cùng hàm với lần nhấn); Enter, Space,
                    // ←/→ không lặp (không kích hoạt hay thu/mở lại).
                    Behavior::List(_) => {
                        if let Some(list_key) =
                            list::list_key(key, &modifiers).filter(|k| k.moves())
                        {
                            list_navigate(env, node, list_key);
                        }
                    }
                    Behavior::Scroll(_)
                    | Behavior::Inert
                    | Behavior::SplitPane(_)
                    | Behavior::Dock(_)
                    | Behavior::Splitter(_)
                    | Behavior::Button { .. }
                    | Behavior::Checkbox { .. }
                    | Behavior::Slider(_)
                    | Behavior::RichText
                    | Behavior::RadioGroup(_)
                    | Behavior::Radio
                    | Behavior::Modal { .. }
                    | Behavior::Canvas(_)
                    | Behavior::ListEntry(_)
                    | Behavior::TabBar(_)
                    | Behavior::TextInput { .. }
                    | Behavior::TextArea { .. } => {}
                }
            }
            Routed::consumed()
        }
        KeyDest::App | KeyDest::Nobody => Routed::consumed(),
    }
}

fn escape_chord<Msg>(env: &Env<'_, Msg>, key: &Key, modifiers: Modifiers) -> bool {
    env.input
        .focus_escape
        .as_ref()
        .is_some_and(|chord| chord.matches(key, modifiers))
}

/// Esc không kèm Ctrl/Alt/Logo.
fn is_escape(key: &Key, modifiers: Modifiers) -> bool {
    matches!(key, Key::Named(NamedKey::Escape)) && is_plain(modifiers)
}

/// Tab / Shift+Tab không kèm Ctrl/Alt/Logo.
fn is_tab(key: &Key, modifiers: Modifiers) -> bool {
    matches!(key, Key::Named(NamedKey::Tab)) && is_plain(modifiers)
}

/// Phím được nhả: tới đích đã ghi của lần nhấn cùng phím vật lý (bước 3). Chỉ được chuyển tiếp nếu lần nhấn đã
/// được chuyển tiếp, và tới đúng widget đó (không theo focus lúc nhả) nếu nó còn trong phạm vi focus.
pub(crate) fn key_released<Msg>(
    env: &mut Env<'_, Msg>,
    key: &Key,
    physical: PhysicalKey,
) -> Routed<Msg> {
    match env.input.keyboard.released(physical, key) {
        KeyDest::Forward(target) => forward_in_scope(env.index, &target),
        KeyDest::Widget(_) | KeyDest::App | KeyDest::Navigation | KeyDest::Nobody => {
            Routed::consumed()
        }
    }
}

/// `TextInput` (bước 4): chữ của lần nhấn vừa rồi đi theo đích của lần nhấn đó (chỉ đích chuyển tiếp còn trong
/// phạm vi focus nhận); văn bản độc lập (ô văn bản rỗng: dán, IME chốt chữ) như [`ime_to_focused`].
pub(crate) fn text_input<Msg>(env: &mut Env<'_, Msg>) -> Routed<Msg> {
    match env.input.keyboard.take_text() {
        Some(KeyDest::Forward(target)) => forward_in_scope(env.index, &target),
        Some(KeyDest::Widget(_) | KeyDest::App | KeyDest::Navigation | KeyDest::Nobody) => {
            Routed::consumed()
        }
        None => ime_to_focused(env),
    }
}

/// `Ime*` và văn bản độc lập: chỉ đến widget đang focus; widget có hành vi riêng (nút) nuốt, widget "app đóng
/// vai" chuyển tiếp cho app. Canvas chỉ nhận khi đã nhận `FocusGained` của đời hiện tại ([`ready_for_keys`]).
pub(crate) fn ime_to_focused<Msg>(env: &mut Env<'_, Msg>) -> Routed<Msg> {
    match focused_node(env.index, env.runtime) {
        Some(node) if forwards_unhandled(node) && ready_for_keys(env.runtime, node) => {
            Routed::forward_to_focused(node.id.clone())
        }
        _ => Routed::consumed(),
    }
}

/// Cổng giao phím: một canvas chỉ nhận **lần nhấn**, văn bản độc lập và `Ime*` khi đời hiện tại của nó đã nhận
/// `FocusGained` (`Seen::focus`); widget khác luôn qua. `UiApp` settle chuyển trạng thái trước mỗi sự kiện, sau
/// `on_key` và sau mỗi `on_message` (bảng thứ tự ở `changes/U-CANVAS.md`), nên cổng chỉ chặn khi app đổi focus qua lại
/// tới mức chạm giới hạn tầng (`UiError::SettleLimit`): khi đó phím bị nuốt thay vì tới canvas trước `FocusGained`
/// của nó. Lần lặp, lần nhả và chữ đi kèm lần nhấn đi theo đích của lần nhấn (đã qua cổng lúc nhấn).
fn ready_for_keys<Msg>(runtime: &UiRuntime, node: &InputNode<Msg>) -> bool {
    match &node.behavior {
        Behavior::Canvas(_) => runtime
            .canvas_life()
            .seen
            .focus
            .as_ref()
            .is_some_and(|life| life.id == node.id && life.generation == node.generation),
        Behavior::Inert
        | Behavior::Button { .. }
        | Behavior::Checkbox { .. }
        | Behavior::Slider(_)
        | Behavior::RichText
        | Behavior::RadioGroup(_)
        | Behavior::Radio
        | Behavior::Modal { .. }
        | Behavior::Scroll(_)
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::Splitter(_)
        | Behavior::List(_)
        | Behavior::ListEntry(_)
        | Behavior::TabBar(_)
        | Behavior::TextInput { .. }
        | Behavior::TextArea { .. } => true,
    }
}

// ---------------------------------------------------------------------------------------------
// Canvas
// ---------------------------------------------------------------------------------------------

/// Nút và mô tả của canvas `id`, nếu `id` là canvas trong `index`.
fn canvas_of<'a, Msg>(
    index: &'a InputIndex<Msg>,
    id: &WidgetId,
) -> Option<(&'a InputNode<Msg>, &'a Canvas<Msg>)> {
    let node = index.node(id)?;
    match &node.behavior {
        Behavior::Canvas(canvas) => Some((node, canvas)),
        Behavior::Inert
        | Behavior::Button { .. }
        | Behavior::Checkbox { .. }
        | Behavior::Slider(_)
        | Behavior::RichText
        | Behavior::RadioGroup(_)
        | Behavior::Radio
        | Behavior::Modal { .. }
        | Behavior::Scroll(_)
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::Splitter(_)
        | Behavior::List(_)
        | Behavior::ListEntry(_)
        | Behavior::TabBar(_)
        | Behavior::TextInput { .. }
        | Behavior::TextArea { .. } => None,
    }
}

fn is_canvas<Msg>(index: &InputIndex<Msg>, id: &WidgetId) -> bool {
    canvas_of(index, id).is_some()
}

/// Đổi `event` sang toạ độ cục bộ của canvas `id` (`translate`) rồi gọi bộ nhận. `focused` là quyết định của
/// dispatch: với phím, chữ và IME, đích đã được chọn theo quy tắc phím nên là `true`.
fn translate_to<Msg>(
    index: &InputIndex<Msg>,
    id: &WidgetId,
    event: &PlatformEvent,
    focused: bool,
    modifiers: Modifiers,
    click_count: u32,
) -> Option<Msg> {
    let (node, canvas) = canvas_of(index, id)?;
    let ctx = EventCtx {
        rect: node.rect,
        focused,
        modifiers,
        click_count: u8::try_from(click_count).unwrap_or(u8::MAX),
    };
    translate(event, &ctx).and_then(|e| call_receiver(canvas, e))
}

/// Chỗ **duy nhất** trong crate gọi bộ nhận của một canvas. Chỉ hai hàm dẫn tới đây, [`next_transition`] và
/// [`deliver_input`], và cả hai chỉ được gọi từ cổng giao của `UiApp` (`settle`, `deliver_input`): người gọi chạy
/// `on_message` của thông điệp trả về **ngay**, trước khi gọi bộ nhận lần nữa (bảng thứ tự ở `changes/U-CANVAS.md`).
fn call_receiver<Msg>(canvas: &Canvas<Msg>, event: CanvasEvent) -> Option<Msg> {
    canvas.emit(event)
}

/// Canvas nhận `PointerMoved`: chủ capture nếu nó là canvas, không có capture thì canvas đang hover.
fn pointer_canvas<Msg>(index: &InputIndex<Msg>, runtime: &UiRuntime) -> Option<WidgetId> {
    match runtime.capture().owner() {
        Some(owner) => is_canvas(index, owner).then(|| owner.clone()),
        None => runtime.hovered().filter(|id| is_canvas(index, id)).cloned(),
    }
}

/// Canvas **có bộ nhận** nhận nút phụ và `Scroll` tại `position`: chủ capture, không có capture thì đích
/// `pointer_target` dưới `position` (không vô hiệu; trên dải thanh cuộn của một `ScrollView` không có canvas nào, U7).
fn listening_canvas<Msg>(
    index: &InputIndex<Msg>,
    runtime: &UiRuntime,
    position: Point,
) -> Option<WidgetId> {
    let id = match runtime.capture().owner() {
        Some(owner) => owner,
        None => match pointer_target(index, position) {
            PointerTarget::Widget(node) => &node.id,
            PointerTarget::Scrollbar(_) | PointerTarget::None => return None,
        },
    };
    canvas_of(index, id)
        .filter(|(_, canvas)| canvas.listens())
        .map(|_| id.clone())
}

/// Đời của nút `node` (id và thế hệ lúc dựng chỉ mục).
fn life_of_node<Msg>(node: &InputNode<Msg>) -> Life {
    Life {
        id: node.id.clone(),
        generation: node.generation,
    }
}

/// Đời của `id` nếu `id` là canvas trong `index`.
fn canvas_life_in<Msg>(index: &InputIndex<Msg>, id: Option<&WidgetId>) -> Option<Life> {
    canvas_of(index, id?).map(|(node, _)| life_of_node(node))
}

/// Bộ nhận của đời `life`: canvas cùng id **và cùng thế hệ** trong chỉ mục hiện tại, không có thì trong chỉ mục của
/// khung trước (`previous`, khi chốt khung). Đời đã kết thúc vì bị gỡ hoặc bị đặt lại chỉ còn ở khung trước, nên
/// sự kiện mất trạng thái của nó tới bộ nhận cũ, không bao giờ tới canvas mới cùng id.
fn receiver<'a, Msg>(
    index: &'a InputIndex<Msg>,
    previous: Option<&'a InputIndex<Msg>>,
    life: &Life,
) -> Option<&'a Canvas<Msg>> {
    std::iter::once(index).chain(previous).find_map(|ix| {
        canvas_of(ix, &life.id)
            .filter(|(node, _)| node.generation == life.generation)
            .map(|(_, canvas)| canvas)
    })
}

/// Gọi bộ nhận của đời `life` (xem [`receiver`]). Dùng cho thông báo **mất** trạng thái: trạng thái bị xoá dù không
/// ai nhận.
fn emit_life<Msg>(
    index: &InputIndex<Msg>,
    previous: Option<&InputIndex<Msg>>,
    life: &Life,
    event: CanvasEvent,
) -> Option<Msg> {
    receiver(index, previous, life).and_then(|canvas| call_receiver(canvas, event))
}

/// Đời `life` có bộ nhận trong chỉ mục hiện tại không (canvas cùng id và thế hệ, có `on_event`).
fn listens<Msg>(index: &InputIndex<Msg>, life: &Life) -> bool {
    receiver(index, None, life).is_some_and(Canvas::listens)
}

/// Giao `event` cho bộ nhận của đời `life`: `Some(thông điệp nó trả)` nếu **đã giao**, `None` nếu đời không có bộ nhận.
/// Dùng cho trạng thái **có được**: người gọi chỉ ghi "đã báo" khi đã giao (ghi sau khi giao, xem `CanvasLife`).
fn deliver<Msg>(index: &InputIndex<Msg>, life: &Life, event: CanvasEvent) -> Option<Option<Msg>> {
    receiver(index, None, life)
        .filter(|canvas| canvas.listens())
        .map(|canvas| call_receiver(canvas, event))
}

/// `Resized` của khung vừa vẽ còn chờ giao: `scale` là `scale_factor` của khung đó, `next` là chỉ số (thứ tự cây) của
/// nút đầu tiên chưa xét. `UiApp` đặt giá trị này **sau khi** khung dựng lại hay layout lại đã được vẽ (`draw`), nên `Resized` không
/// bao giờ tới trước hình của cỡ đó; cổng giao từng cái theo thứ tự cây.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PendingSizes {
    scale: f32,
    next: usize,
}

impl PendingSizes {
    pub(crate) fn new(scale: f32) -> Self {
        Self { scale, next: 0 }
    }
}

/// Canvas **có bộ nhận** đầu tiên từ `due.next` mà cỡ do layout cấp (hoặc `scale_factor`) khác cỡ đã giao cho **đời**
/// đó (đời mới luôn nhận lần đầu): chỉ số nút, đời, sự kiện. Chỉ hỏi, không ghi.
fn next_size_event<Msg>(
    index: &InputIndex<Msg>,
    runtime: &UiRuntime,
    due: PendingSizes,
) -> Option<(usize, Life, CanvasEvent)> {
    let lives = runtime.canvas_life();
    index
        .nodes
        .iter()
        .enumerate()
        .skip(due.next)
        .find_map(|(i, node)| {
            let Behavior::Canvas(canvas) = &node.behavior else {
                return None;
            };
            let life = life_of_node(node);
            canvas
                .listens()
                .then(|| lives.size_event(&life, node.rect.size, due.scale))
                .flatten()
                .map(|event| (i, life, event))
        })
}

/// Bước (a) của cổng giao (`UiApp::settle`): giao **một** việc đang chờ cho canvas, theo thứ tự ưu tiên, rồi trả lại để
/// `UiApp` chạy `on_message` của thông điệp (nếu có) **trước** khi hỏi việc kế (việc kế được tính lại từ trạng thái sau
/// `on_message` đó). `None`: không còn việc gì (vùng IME đã được đồng bộ); `Some(thông điệp)`: đã giao một việc.
///
/// Thứ tự: `Resized` của khung vừa vẽ (`InputState::sizes`, theo thứ tự cây), mất trạng thái của các đời đã kết thúc
/// (`CanvasLife::retire`, và `CaptureLost` của lần nhả bị mất, tới bộ nhận của chính đời đó), rồi `CaptureLost` (mất
/// capture mà người dùng không nhả), `PointerLeft` (hover rời canvas), `FocusLost`, `FocusGained`. Hết việc thì báo vùng
/// IME của canvas đang focus cho host nếu vùng đổi (host từ chối thì không ghi, lần sau báo lại).
///
/// Ghi sau khi giao (`CanvasLife`): `Seen` chỉ ghi đời có bộ nhận; `FocusGained` không tới được ai (canvas focus được
/// nhưng chưa có `on_event`) thì đời đó **không** thành "đã focus", nên lần đồng bộ đầu tiên sau khi app gắn bộ nhận
/// phát `FocusGained`, trước mọi phím (cổng [`ready_for_keys`]). Nhận hover/capture không phát gì nên chỉ cần có bộ
/// nhận lúc ghi. Mất trạng thái thì luôn xoá. Vì `FocusLost` và `FocusGained` là hai bước, `on_message` của `FocusLost`
/// chuyển focus đi nơi khác thì `FocusGained` tới đích **mới**, không tới đích cũ chưa ai báo.
///
/// Mọi so sánh theo **đời** (id và thế hệ): canvas mới cùng id sau khi tổ tiên đổi loại không phải canvas cũ, nên
/// trạng thái của nó (ví dụ hover vì con trỏ vẫn nằm đó) được xét như của canvas mới. `previous`: chỉ mục của khung
/// trước khi khung vừa chốt còn thông báo mất trạng thái chờ giao (nơi còn bộ nhận của các đời vừa kết thúc).
pub(crate) fn next_transition<Msg>(
    index: &InputIndex<Msg>,
    previous: Option<&InputIndex<Msg>>,
    runtime: &mut UiRuntime,
    input: &mut InputState,
    host: &mut dyn UiHost,
) -> Option<Option<Msg>> {
    if let Some(due) = input.sizes {
        match next_size_event(index, runtime, due) {
            Some((i, life, event)) => {
                input.sizes = Some(PendingSizes { next: i + 1, ..due });
                let (node, canvas) = canvas_of(index, &life.id)?;
                let size = node.rect.size;
                let message = call_receiver(canvas, event);
                runtime.canvas_life().size_delivered(&life, size, due.scale);
                return Some(message);
            }
            None => input.sizes = None,
        }
    }
    let capture = canvas_life_in(index, runtime.capture().owner());
    let hover = canvas_life_in(index, runtime.hovered());
    let focus = canvas_life_in(index, runtime.focused());
    let lives = runtime.canvas_life_mut();
    if let Some((life, event)) = lives.next_farewell() {
        return Some(emit_life(index, previous, &life, event));
    }
    if lives.seen.capture != capture {
        let old = lives.seen.capture.take();
        lives.seen.capture = capture.filter(|new| listens(index, new));
        if let Some(old) = old {
            return Some(emit_life(index, previous, &old, CanvasEvent::CaptureLost));
        }
    }
    if lives.seen.hover != hover {
        let old = lives.seen.hover.take();
        lives.seen.hover = hover.filter(|new| listens(index, new));
        if let Some(old) = old {
            return Some(emit_life(index, previous, &old, CanvasEvent::PointerLeft));
        }
    }
    if lives.seen.focus != focus {
        if let Some(old) = lives.seen.focus.take() {
            // Widget khác có thể đặt vùng IME khác trong lúc canvas không có focus: lần focus sau xét lại.
            lives.ime_forget(&old);
            return Some(emit_life(index, previous, &old, CanvasEvent::FocusLost));
        }
        if let Some(new) = focus
            && let Some(message) = deliver(index, &new, CanvasEvent::FocusGained)
        {
            lives.seen.focus = Some(new);
            return Some(message);
        }
    }
    canvas_ime(index, runtime, input, host);
    None
}

/// Báo vùng IME của canvas mà đời hiện tại đã nhận `FocusGained` cho host khi vùng **của nó** đổi (hoặc nó vừa nhận
/// focus); canvas bỏ vùng thì quên vùng nó đã báo.
pub(crate) fn canvas_ime<Msg>(
    index: &InputIndex<Msg>,
    runtime: &mut UiRuntime,
    input: &mut InputState,
    host: &mut dyn UiHost,
) {
    let lives = runtime.canvas_life_mut();
    if let Some(life) = &lives.seen.focus
        && let Some((node, canvas)) = canvas_of(index, &life.id)
    {
        match canvas.ime_area {
            // Canvas chỉ báo khi vùng của chính nó đổi (không giành lại vùng mỗi lần app đặt vùng khác); việc gửi đi
            // qua trạng thái chung nên không gửi thừa. Host từ chối thì thử lại ở lần sau.
            Some(local) => {
                let area = ime_area_absolute(node.rect, local);
                if lives.ime_changed(life, area)
                    && report_ime_area(&mut input.ime_area, host, area).is_ok()
                {
                    lives.ime_delivered(life, area);
                }
            }
            // Canvas bỏ vùng (vòng đời L8): quên vùng nó đã báo, vì trong lúc này bên khác có thể đặt vùng khác;
            // lần nó khai báo lại được xét với vùng host đang giữ lúc đó.
            None => lives.ime_forget(life),
        }
    }
}

/// [`next_transition`] lúc này còn việc không (chỉ hỏi, không phát, không ghi): còn `Resized` chờ giao, còn thông báo mất
/// trạng thái chờ giao, hoặc trạng thái đã báo (`Seen`) khác điều một lần đồng bộ sẽ ghi (đời có bộ nhận đang giữ
/// capture, hover, focus). Ngay sau khi `next_transition` trả `None`, luôn `false`. `UiApp` dùng khi chạm giới hạn tầng
/// để biết có `SettleLimit` không.
pub(crate) fn transitions_pending<Msg>(
    index: &InputIndex<Msg>,
    runtime: &UiRuntime,
    input: &InputState,
) -> bool {
    let want =
        |id: Option<&WidgetId>| canvas_life_in(index, id).filter(|life| listens(index, life));
    let lives = runtime.canvas_life();
    input
        .sizes
        .is_some_and(|due| next_size_event(index, runtime, due).is_some())
        || lives.has_farewells()
        || lives.seen.capture != want(runtime.capture().owner())
        || lives.seen.hover != want(runtime.hovered())
        || lives.seen.focus != want(runtime.focused())
}

/// Báo vùng IME `area` cho host trừ khi nó đã là vùng cuối cùng **thực sự gửi đi** (`last`, chung cho app và canvas:
/// [`InputState::ime_area`]). Host từ chối (vùng không hữu hạn hoặc kích thước âm) thì lỗi trả về và `last` giữ
/// nguyên, nên không gì bị coi là đã gửi.
pub(crate) fn report_ime_area(
    last: &mut Option<Rect>,
    host: &mut dyn UiHost,
    area: Rect,
) -> Result<(), Error> {
    if *last == Some(area) {
        return Ok(());
    }
    host.set_ime_cursor_area(area)?;
    *last = Some(area);
    Ok(())
}

/// Sự kiện chờ giao của một bước định tuyến (lấy ra khỏi `routed`): sự kiện con trỏ bước đó đã ghi, hoặc phím,
/// `TextInput`, `Ime*` mà các bước phím đã **chuyển tiếp** tới một canvas hay một ô nhập văn bản (khi đó sự kiện không
/// tới app nữa). Đích khác giữ nguyên.
pub(crate) fn take_canvas_input<Msg>(
    index: &InputIndex<Msg>,
    routed: &mut Routed<Msg>,
    event: &PlatformEvent,
) -> Option<CanvasInput> {
    if let Some(input) = routed.canvas.take() {
        return Some(input);
    }
    let target = routed
        .target
        .as_ref()
        .filter(|id| routed.forward && receives_input(index, id))?
        .clone();
    routed.forward = false;
    routed.target = None;
    Some(CanvasInput::Keyboard {
        event: event.clone(),
        target,
        focused_only: routed.focused_only,
    })
}

/// Bước (b) và (c) của cổng giao `UiApp::deliver_input`, gọi **sau** khi mọi chuyển trạng thái đang chờ đã giao và
/// `on_message` của chúng đã chạy: tính đích của `pending` theo trạng thái **lúc này** rồi gọi bộ nhận (một lần).
/// `None` nếu không còn đích (sự kiện bị bỏ) hoặc bộ nhận không trả thông điệp.
///
/// - Con trỏ: theo [`PointerTo`] (chủ capture, đời vừa nhả, đích hover, canvas có bộ nhận dưới điểm), không theo focus;
///   `click_count` đọc lúc giao (nút chính: chuỗi nhấp; nút phụ: 1).
/// - Phím, chữ, IME: đích do máy trạng thái bàn phím chọn (ngay sau settle, xem `UiApp::route`); đích độc lập chỉ còn
///   hiệu lực nếu vẫn đang focus và đời của nó đã nhận `FocusGained` ([`ready_for_keys`]), không thì bị bỏ.
/// - `WindowFocus`: canvas mà đời hiện tại đã nhận `FocusGained`.
/// - **Phạm vi modal** (U-OVERLAY), cho mọi loại trên: đích tính được mà nằm ngoài phạm vi hiện tại (dưới modal trên
///   cùng) thì sự kiện bị bỏ ([`canvas_in_scope`]). Canvas trong modal trên cùng nhận bình thường.
pub(crate) fn deliver_input<Msg>(
    index: &InputIndex<Msg>,
    runtime: &UiRuntime,
    input: &InputState,
    pending: &CanvasInput,
) -> Option<Msg> {
    match pending {
        CanvasInput::Pointer { event, to } => {
            let id = match to {
                PointerTo::Captor => runtime.capture().owner().cloned(),
                PointerTo::Released(life) => (canvas_life_in(index, Some(&life.id)).as_ref()
                    == Some(life))
                .then(|| life.id.clone()),
                PointerTo::Hover => pointer_canvas(index, runtime),
                PointerTo::Listening(position) => listening_canvas(index, runtime, *position),
            }
            .filter(|id| canvas_in_scope(index, id))?;
            let click_count = match event {
                PlatformEvent::PointerButton {
                    button: PointerButton::Primary,
                    ..
                } => runtime.canvas_life().click_count(),
                PlatformEvent::PointerButton { .. } => 1,
                _ => 0,
            };
            let focused = runtime.focused() == Some(&id);
            translate_to(index, &id, event, focused, input.modifiers, click_count)
        }
        CanvasInput::Keyboard {
            event,
            target,
            focused_only,
        } => {
            let valid = canvas_in_scope(index, target)
                && (!*focused_only
                    || focused_node(index, runtime)
                        .is_some_and(|node| node.id == *target && ready_for_keys(runtime, node)));
            valid
                .then(|| translate_to(index, target, event, true, input.modifiers, 0))
                .flatten()
        }
        CanvasInput::WindowFocus(window_focused) => {
            let life = runtime
                .canvas_life()
                .seen
                .focus
                .as_ref()
                .filter(|life| canvas_in_scope(index, &life.id))?;
            emit_life(index, None, life, CanvasEvent::WindowFocus(*window_focused))
        }
    }
}

/// Vị từ phạm vi modal của cổng giao ([`deliver_input`]): canvas `id` còn nhận sự kiện đầu vào lúc giao khi và chỉ khi nó
/// nằm trong phạm vi focus và hit-test của chỉ mục hiện tại (cây con của modal trên cùng; cả cây nếu không có modal).
///
/// Các bước định tuyến đã chọn đích trong phạm vi (`pointer_target`, [`key_target_in_scope`]), và khi một modal mở thì
/// lần chốt khung đã bỏ focus, hover và capture của canvas nền (`settle_focus`, `sync_pointer`, [`settle_capture`]), nên
/// vị từ này là chốt chặn cuối ở chính cổng: không đường nào (kể cả đích đã ghi của lần nhấn phím) giao được đầu vào cho
/// canvas dưới modal. Không áp cho thông báo **mất** trạng thái (`CaptureLost`, `PointerLeft`, `FocusLost`: bảng
/// "Đường giao sự kiện × trạng thái modal" ở `changes/U-OVERLAY.md`): canvas nền vẫn được báo là đã mất chúng.
fn canvas_in_scope<Msg>(index: &InputIndex<Msg>, id: &WidgetId) -> bool {
    index.in_scope(id)
}

// ---------------------------------------------------------------------------------------------
// Ô nhập văn bản
// ---------------------------------------------------------------------------------------------

/// Mô tả của ô nhập `id` trong `index`, nếu `id` là ô nhập.
pub(crate) fn text_input_of<'a, Msg>(
    index: &'a InputIndex<Msg>,
    id: &WidgetId,
) -> Option<&'a TextInput<Msg>> {
    match &index.node(id)?.behavior {
        Behavior::TextInput { spec, .. } => Some(spec),
        Behavior::Inert
        | Behavior::Button { .. }
        | Behavior::Checkbox { .. }
        | Behavior::Slider(_)
        | Behavior::RichText
        | Behavior::RadioGroup(_)
        | Behavior::Radio
        | Behavior::Modal { .. }
        | Behavior::Canvas(_)
        | Behavior::Scroll(_)
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::Splitter(_)
        | Behavior::TabBar(_)
        | Behavior::List(_)
        | Behavior::ListEntry(_)
        | Behavior::TextArea { .. } => None,
    }
}

/// Mô tả của ô nhiều dòng `id` trong `index`, nếu `id` là ô nhiều dòng.
pub(crate) fn text_area_of<'a, Msg>(
    index: &'a InputIndex<Msg>,
    id: &WidgetId,
) -> Option<&'a TextArea<Msg>> {
    match &index.node(id)?.behavior {
        Behavior::TextArea { spec, .. } => Some(spec),
        Behavior::Inert
        | Behavior::Button { .. }
        | Behavior::Checkbox { .. }
        | Behavior::Slider(_)
        | Behavior::RichText
        | Behavior::RadioGroup(_)
        | Behavior::Radio
        | Behavior::Modal { .. }
        | Behavior::Canvas(_)
        | Behavior::Scroll(_)
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::Splitter(_)
        | Behavior::TabBar(_)
        | Behavior::List(_)
        | Behavior::ListEntry(_)
        | Behavior::TextInput { .. } => None,
    }
}

/// Ô nhập một dòng hay nhiều dòng.
fn is_text_editor<Msg>(behavior: &Behavior<Msg>) -> bool {
    matches!(
        behavior,
        Behavior::TextInput { .. } | Behavior::TextArea { .. }
    )
}

/// Đích chuyển tiếp mà cổng giao nhận thay app: canvas hay ô nhập văn bản ([`take_canvas_input`]).
fn receives_input<Msg>(index: &InputIndex<Msg>, id: &WidgetId) -> bool {
    is_canvas(index, id)
        || index
            .node(id)
            .is_some_and(|node| is_text_editor(&node.behavior))
}

/// Ô nhập có con trỏ nhấp nháy: [`focused_text_input`] còn vùng thấy được (ô đã cuộn khuất thì không hẹn giờ, không xin khung).
pub(crate) fn blinking_text_input<Msg>(
    index: &InputIndex<Msg>,
    runtime: &UiRuntime,
) -> Option<WidgetId> {
    focused_text_input(index, runtime).filter(|id| index.node(id).is_some_and(|node| !node.empty))
}

/// Ô nhập đang focus (không vô hiệu), nếu có: chủ của vùng IME.
pub(crate) fn focused_text_input<Msg>(
    index: &InputIndex<Msg>,
    runtime: &UiRuntime,
) -> Option<WidgetId> {
    focused_node(index, runtime)
        .filter(|node| !node.disabled && is_text_editor(&node.behavior))
        .map(|node| node.id.clone())
}

/// Bước (b) của cổng giao cho ô nhập văn bản (mục "Ô nhập văn bản" ở `//!`), gọi sau khi mọi chuyển trạng thái đã giao:
/// đích của `pending` tính **lúc này** và sự kiện đã đổi sang [`TextEvent`], nếu đích là một ô nhập còn nhận được:
///
/// - phím, chữ, IME: đích do máy trạng thái bàn phím chọn; đích độc lập (`focused_only`) phải vẫn đang focus;
/// - nhấn nút chính (`PointerTo::Captor`) và rê (`PointerTo::Hover`): chủ pointer capture lúc này;
/// - mọi loại: ô nằm trong phạm vi modal hiện tại ([`canvas_in_scope`], cùng vị từ với canvas), không vô hiệu, có vùng.
///
/// `None`: đích không phải ô nhập (cổng thử đường canvas), hoặc ô không còn nhận (sự kiện bị bỏ), hoặc sự kiện không có
/// nghĩa với ô (lần nhả phím, `ImeEnabled`).
pub(crate) fn text_input_event<Msg>(
    index: &InputIndex<Msg>,
    runtime: &UiRuntime,
    input: &InputState,
    pending: &CanvasInput,
) -> Option<(WidgetId, TextEvent)> {
    let (id, event) = match pending {
        CanvasInput::Keyboard {
            event,
            target,
            focused_only,
        } => {
            let valid = !*focused_only
                || focused_node(index, runtime)
                    .is_some_and(|node| node.id == *target && ready_for_keys(runtime, node));
            if !valid {
                return None;
            }
            (target, event)
        }
        CanvasInput::Pointer {
            event,
            to: PointerTo::Captor | PointerTo::Hover,
        } => (runtime.capture().owner()?, event),
        CanvasInput::Pointer {
            to: PointerTo::Released(_) | PointerTo::Listening(_),
            ..
        }
        | CanvasInput::WindowFocus(_) => return None,
    };
    let node = index.node(id)?;
    if !is_text_editor(&node.behavior)
        || node.disabled
        || !node.reachable
        || !canvas_in_scope(index, id)
    {
        return None;
    }
    Some((id.clone(), text_event(event, input.modifiers)?))
}

/// Sự kiện nền tảng đã tới ô nhập, theo nghĩa của ô. Lần nhả phím, `ImeEnabled`, nút khác nút chính: `None`.
fn text_event(event: &PlatformEvent, modifiers: Modifiers) -> Option<TextEvent> {
    match event {
        PlatformEvent::Key {
            key,
            state: ButtonState::Pressed,
            repeat,
            modifiers,
            ..
        } => Some(TextEvent::Key {
            key: key.clone(),
            modifiers: *modifiers,
            repeat: *repeat,
        }),
        PlatformEvent::TextInput(text) => Some(TextEvent::Commit(text.clone())),
        PlatformEvent::ImePreedit { text, cursor } => {
            Some(TextEvent::Preedit(Preedit::new(text.clone(), *cursor)))
        }
        PlatformEvent::ImeDisabled => Some(TextEvent::ImeEnded),
        PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Pressed,
            position,
        } => Some(TextEvent::Press {
            at: *position,
            extend: modifiers.shift,
        }),
        PlatformEvent::PointerMoved { position } => Some(TextEvent::Drag { at: *position }),
        _ => None,
    }
}

/// Đồng bộ `value` (và `max_len`) của mọi ô nhập trong chỉ mục vừa dựng vào state soạn thảo của runtime (`set_edit`):
/// ô mới (hay vừa bị đặt lại) nhận state mới, con trỏ ở cuối; ô cũ giữ con trỏ, vùng chọn và preedit, chuỗi trùng thì
/// không đổi gì (`TextInput::synced`). Chỉ gọi khi `view` vừa được dựng lại (`UiApp::rebuild`); khung chỉ layout lại dùng
/// [`init_text_values`]. O(số node + tổng độ dài
/// chuỗi của các ô).
pub(crate) fn sync_text_values<Msg>(index: &InputIndex<Msg>, runtime: &mut UiRuntime) {
    for node in &index.nodes {
        let current = || runtime.state(&node.id).and_then(|s| s.edit.clone());
        if let Some(edit) = synced_text(&node.behavior, current) {
            runtime.set_edit(&node.id, Some(edit));
        }
    }
}

/// Như [`sync_text_values`] nhưng chỉ cho ô **chưa có** state soạn thảo: ô trong hàng ảo vừa dựng ở một khung không gọi `view`
/// (`UiApp::relayout`). Ô đã có state thì giữ nguyên: cây của khung đó có thể cũ hơn chữ đang có trong ô.
pub(crate) fn init_text_values<Msg>(index: &InputIndex<Msg>, runtime: &mut UiRuntime) {
    for node in &index.nodes {
        if runtime.state(&node.id).is_some_and(|s| s.edit.is_none())
            && let Some(edit) = synced_text(&node.behavior, || None)
        {
            runtime.set_edit(&node.id, Some(edit));
        }
    }
}

/// State soạn thảo của ô nhập có hành vi `behavior` sau khi nhận `value` của cây; `None` nếu không phải ô nhập.
fn synced_text<Msg>(
    behavior: &Behavior<Msg>,
    current: impl FnOnce() -> Option<TextEditState>,
) -> Option<TextEditState> {
    match behavior {
        Behavior::TextInput { spec, .. } => Some(spec.synced(current())),
        Behavior::TextArea { spec, .. } => Some(spec.synced(current())),
        Behavior::Inert
        | Behavior::Button { .. }
        | Behavior::Checkbox { .. }
        | Behavior::Slider(_)
        | Behavior::RichText
        | Behavior::RadioGroup(_)
        | Behavior::Radio
        | Behavior::Modal { .. }
        | Behavior::Canvas(_)
        | Behavior::Scroll(_)
        | Behavior::SplitPane(_)
        | Behavior::Dock(_)
        | Behavior::Splitter(_)
        | Behavior::TabBar(_)
        | Behavior::List(_)
        | Behavior::ListEntry(_) => None,
    }
}

/// Khung đã vẽ của mọi ô nhập trong chỉ mục (`widgets::text_input::frame_of`), từ layout của cùng khung, **chưa chốt**:
/// không đổi runtime (độ lệch cuộn ngang nằm trong khung). Bảng vị trí con trỏ được dùng lại từ `previous` (khung đã chốt)
/// khi chữ của ô không đổi. `UiApp` gọi ngay trước mỗi lần vẽ và chỉ chốt kết quả khi lần vẽ thành công.
pub(crate) fn text_frames<Msg>(
    index: &InputIndex<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    previous: &TextFrames,
    metrics: &mut dyn CaretMetrics,
    input: &FrameInput<'_>,
) -> TextFrames {
    let mut frames = TextFrames::default();
    for node in &index.nodes {
        let Behavior::TextInput { spec, style } = &node.behavior else {
            continue;
        };
        let Some(layout_node) = layout.get(&node.id) else {
            continue;
        };
        let spec = FrameSpec {
            style: style.text_style(&input.theme.typography),
            placeholder: &spec.placeholder,
            disabled: node.disabled,
        };
        let before = previous.get(&node.id);
        if let Some(frame) = frame_of(
            &node.id,
            &spec,
            layout_node,
            runtime,
            before,
            metrics,
            input,
        ) {
            frames.insert(node.id.clone(), frame);
        }
    }
    frames
}

/// Khung đã vẽ của mọi ô nhiều dòng trong chỉ mục (`widgets::text_area::frame_of`), như [`text_frames`]: từ layout của
/// cùng khung, **chưa chốt**, không đổi runtime; bố cục đoạn khớp được dùng lại từ `previous` (khung đã chốt).
pub(crate) fn area_frames<Msg>(
    index: &InputIndex<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    previous: &AreaFrames,
    metrics: &mut dyn CaretMetrics,
    input: &FrameInput<'_>,
) -> AreaFrames {
    let mut frames = AreaFrames::default();
    for node in &index.nodes {
        let Behavior::TextArea { spec, style } = &node.behavior else {
            continue;
        };
        let Some(layout_node) = layout.get(&node.id) else {
            continue;
        };
        let area = AreaSpec {
            style: style.text_style(&input.theme.typography),
            placeholder: &spec.placeholder,
            disabled: node.disabled,
            wrap: spec.wrap,
        };
        if let Some(frame) = text_area::frame_of(
            &node.id,
            &area,
            layout_node,
            runtime,
            previous.get(&node.id),
            metrics,
            input,
        ) {
            frames.insert(node.id.clone(), frame);
        }
    }
    frames
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layouts::LayoutNode;

    fn id(n: usize) -> WidgetId {
        WidgetId::root().positional_child(n)
    }

    fn node(i: usize, parent: Option<usize>, end: usize, focusable: bool) -> InputNode<()> {
        InputNode {
            id: id(i),
            generation: 0,
            parent,
            end,
            depth: usize::from(parent.is_some()),
            rect: Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0)),
            content: Rect::default(),
            clip: None,
            behavior: Behavior::Inert,
            block: false,
            disabled: false,
            focusable,
            capture: KeyCapture::NONE,
            cursor: CursorIcon::Default,
            target: focusable,
            interactive: focusable,
            empty: false,
            reachable: true,
            scroll: None,
            split: None,
            dock: None,
            rich: None,
            down_activates: false,
            on_context_menu: None,
            tooltip: None,
        }
    }

    fn focus_of(ids: &[usize]) -> FocusIndex {
        FocusIndex::new(ids.iter().map(|&i| id(i)).collect())
    }

    #[test]
    fn step_cycles_forward_and_backward() {
        let f = focus_of(&[1, 2, 3]);
        assert_eq!(f.step(None, false, |_, _| true), Some(&id(1)));
        assert_eq!(f.step(None, true, |_, _| true), Some(&id(3)));
        assert_eq!(
            f.step(Some(&id(3)), false, |_, _| true),
            Some(&id(1)),
            "quay vòng"
        );
        assert_eq!(
            f.step(Some(&id(1)), true, |_, _| true),
            Some(&id(3)),
            "quay vòng lùi"
        );
        assert_eq!(f.step(Some(&id(2)), false, |_, _| true), Some(&id(3)));
        assert_eq!(
            f.step(Some(&id(9)), false, |_, _| true),
            Some(&id(1)),
            "ngoài phạm vi: về đầu"
        );
        assert_eq!(focus_of(&[]).step(None, false, |_, _| true), None);
    }

    #[test]
    fn skip_subtree_jumps_over_descendants_and_ends_in_none_when_alone() {
        let parent = id(1);
        let child = parent.positional_child(0);
        let f = FocusIndex::new(vec![parent.clone(), child.clone(), id(2)]);
        assert_eq!(f.skip_subtree(&parent, |_, _| true), Some(&id(2)));
        assert_eq!(
            f.skip_subtree(&id(2), |_, _| true),
            Some(&parent),
            "quay vòng"
        );
        let lone = focus_of(&[1]);
        assert_eq!(lone.skip_subtree(&id(1), |_, _| true), None);
        assert_eq!(
            f.skip_subtree(&id(7), |_, _| true),
            Some(&parent),
            "không thuộc phạm vi: như Tab"
        );
    }

    /// Phạm vi modal: hit-test chỉ xét cây con của nút gốc phạm vi, phần còn lại bị chặn.
    #[test]
    fn a_scope_blocks_hits_outside_its_subtree() {
        // 0: nền (focus được); 1: modal; 2: con của modal (focus được).
        let mut nodes = vec![
            node(0, None, 3, true),
            node(1, Some(0), 3, false),
            node(2, Some(1), 3, true),
        ];
        nodes[1].rect = Rect::new(Point::new(2.0, 2.0), Size::new(4.0, 4.0));
        nodes[2].rect = Rect::new(Point::new(3.0, 3.0), Size::new(2.0, 2.0));
        let index = InputIndex {
            by_id: nodes
                .iter()
                .enumerate()
                .map(|(i, n)| (n.id.clone(), i))
                .collect(),
            nodes,
            focus: focus_of(&[2]),
            scope: Some(1..3),
            list_rows: Vec::new(),
            ordinals: Vec::new(),
            end_reports: Vec::new(),
            has_tooltips: false,
        };
        assert_eq!(index.hit(Point::new(3.5, 3.5)).map(|n| &n.id), Some(&id(2)));
        assert!(
            index.hit(Point::new(8.0, 8.0)).is_none(),
            "ngoài modal bị chặn dù nền focus được"
        );
        assert!(
            index.hit(Point::new(2.5, 2.5)).is_none(),
            "modal không phải đích"
        );
    }

    #[test]
    fn build_computes_parent_end_and_hit_order() {
        use crate::components::Element;
        let tree: Element<()> = Element::column(vec![
            Element::row(vec![Element::label("a"), Element::button("b", ())]),
            Element::button("c", ()),
        ]);
        let layout = LayoutTree::from_nodes(
            crate::runtime::resolve_ids(&tree)
                .unwrap()
                .into_iter()
                .map(|w| {
                    LayoutNode::new(
                        w.id,
                        w.tag,
                        Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0)),
                    )
                })
                .collect(),
        );
        let index = InputIndex::build(&tree, &layout, &UiRuntime::new());
        let parents: Vec<_> = index.nodes.iter().map(|n| n.parent).collect();
        assert_eq!(parents, [None, Some(0), Some(1), Some(1), Some(0)]);
        let ends: Vec<_> = index.nodes.iter().map(|n| n.end).collect();
        assert_eq!(ends, [5, 4, 3, 4, 5]);
        // Mọi nút cùng một rect: nút sau trong duyệt trước nằm trên, là nút "c".
        assert_eq!(index.hit(Point::new(1.0, 1.0)).map(|n| &n.id), Some(&id(1)));
        assert_eq!(index.focus.order().len(), 2);
    }

    /// Cây `column[a, m[b, c], d]` (nút 0..=5 theo thứ tự duyệt trước), chỉ mục có phạm vi focus là cây con
    /// của `m` (nút 2, `2..5`): `m` là `Panel` chứ không phải modal, nên phạm vi được ép ở đây.
    fn modal_scoped() -> (Element<()>, InputIndex<()>) {
        let tree: Element<()> = Element::column(vec![
            Element::button("a", ()).with_key("a"),
            Element::panel(vec![
                Element::button("b", ()).with_key("b"),
                Element::button("c", ()).with_key("c"),
            ])
            .with_key("m"),
            Element::button("d", ()).with_key("d"),
        ]);
        let layout = LayoutTree::from_nodes(
            crate::runtime::resolve_ids(&tree)
                .unwrap()
                .into_iter()
                .map(|w| {
                    LayoutNode::new(
                        w.id,
                        w.tag,
                        Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0)),
                    )
                })
                .collect(),
        );
        let built = InputIndex::build(&tree, &layout, &UiRuntime::new());
        assert_eq!(built.nodes.len(), 6);
        assert_eq!(built.focus.order().len(), 4, "không phạm vi: cả bốn nút");
        let scope = built.nodes[2].end;
        assert_eq!(scope, 5, "m chứa b và c");
        let index = InputIndex::with_scope(built.nodes, Some(2..scope));
        (tree, index)
    }

    /// Lớp phòng thủ thứ hai của quy tắc "modal không bao giờ nhận focus": dù nút `modal` bị đánh dấu focus được trong
    /// chỉ mục (`is_focusable` đã chặn từ gốc), widget ban đầu chỉ được chọn trong hậu duệ của nó.
    #[test]
    fn initial_focus_target_never_picks_the_modal_node_itself() {
        use crate::id::Key;
        // 0: nền; 1: modal `dialog` (đánh dấu focus được); 2: nút `x` trong modal; 3: nút `dialog` trong modal.
        let modal_id = WidgetId::root().keyed_child(Key::new("dialog"));
        let mut nodes = vec![
            node(0, None, 4, false),
            node(1, Some(0), 4, true),
            node(2, Some(1), 4, true),
            node(3, Some(1), 4, true),
        ];
        nodes[1].id = modal_id.clone();
        nodes[2].id = modal_id.keyed_child(Key::new("x"));
        nodes[3].id = modal_id.keyed_child(Key::new("dialog"));
        let index = InputIndex::with_scope(nodes, Some(1..4));
        assert_eq!(
            initial_focus_target(&index, 1, None),
            Some(modal_id.keyed_child(Key::new("x"))),
            "không khóa: widget đầu tiên của nội dung, không phải modal"
        );
        assert_eq!(
            initial_focus_target(&index, 1, Some(&Key::new("dialog"))),
            Some(modal_id.keyed_child(Key::new("dialog"))),
            "khóa trùng khóa modal: khớp nút con, không phải modal"
        );
        // Modal không có hậu duệ focus được: `None`, không tự nhận.
        let nodes = vec![node(0, None, 2, false), node(1, Some(0), 2, true)];
        let index = InputIndex::with_scope(nodes, Some(1..2));
        assert_eq!(initial_focus_target(&index, 1, None), None);
    }

    /// Hợp đồng cho U-OVERLAY: thứ tự Tab chỉ gồm widget focus được trong phạm vi modal.
    #[test]
    fn the_focus_order_is_limited_to_the_scope() {
        let (_, index) = modal_scoped();
        let (a, b, c, d) = (
            index.nodes[1].id.clone(),
            index.nodes[3].id.clone(),
            index.nodes[4].id.clone(),
            index.nodes[5].id.clone(),
        );
        assert_eq!(index.focus.order(), [b.clone(), c.clone()]);
        assert_eq!(index.focus.step(None, false, |_, _| true), Some(&b));
        assert_eq!(
            index.focus.step(Some(&c), false, |_, _| true),
            Some(&b),
            "quay vòng trong modal"
        );
        assert_eq!(index.focus.step(Some(&b), true, |_, _| true), Some(&c));
        assert_eq!(
            index.focus.step(Some(&a), false, |_, _| true),
            Some(&b),
            "focus đang ở ngoài modal: Tab vào trong"
        );
        // `UiCx::focus` chỉ nhận id mà `contains` chấp nhận.
        assert!(index.focus.contains(&b) && index.focus.contains(&c));
        assert!(!index.focus.contains(&a), "nền ngoài modal bị từ chối");
        assert!(!index.focus.contains(&d), "nền ngoài modal bị từ chối");
    }

    #[test]
    fn settle_focus_drops_a_focus_or_request_outside_the_scope() {
        let (tree, index) = modal_scoped();
        let (a, c, d) = (
            index.nodes[1].id.clone(),
            index.nodes[4].id.clone(),
            index.nodes[5].id.clone(),
        );
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&tree).unwrap();
        runtime.set_focus(Some(a));
        settle_focus(&index.focus, &mut runtime, None);
        assert_eq!(runtime.focused(), None, "focus ra ngoài phạm vi bị bỏ");
        settle_focus(&index.focus, &mut runtime, Some(d));
        assert_eq!(runtime.focused(), None, "yêu cầu focus ngoài phạm vi bị bỏ");
        settle_focus(&index.focus, &mut runtime, Some(c.clone()));
        assert_eq!(runtime.focused(), Some(&c));
    }

    /// Cổng giao kiểm phạm vi modal **lúc giao** ([`canvas_in_scope`]): sự kiện đầu vào đã ghi đích là một canvas nằm
    /// dưới modal trên cùng (phím theo đích đã ghi của lần nhấn, lần nhả chuột của đời vừa nhả capture) không tới bộ nhận
    /// của nó; cùng sự kiện, không có modal, thì tới. Đột biến "bỏ vị từ phạm vi ở `deliver_input`" làm đỏ test này (các
    /// test tích hợp ở `tests/canvas_modal.rs` không bắt được vì bước định tuyến và lần chốt khung đã chặn trước).
    #[test]
    fn the_delivery_gate_drops_input_for_a_canvas_under_the_modal() {
        use crate::engine::input::ButtonState;
        use std::sync::{Arc, Mutex};
        let seen: Arc<Mutex<Vec<CanvasEvent>>> = Arc::default();
        let log = Arc::clone(&seen);
        let canvas = Canvas::new(|_| crate::engine::display_list::DisplayList::new()).on_event(
            move |event| {
                log.lock().expect("nhật ký").push(event);
                Some(())
            },
        );
        // 0: gốc; 1: canvas nền; 2: modal (phạm vi `2..3`).
        let mut nodes = vec![
            node(0, None, 3, false),
            node(1, Some(0), 2, true),
            node(2, Some(0), 3, false),
        ];
        nodes[1].behavior = Behavior::Canvas(canvas);
        nodes[2].behavior = Behavior::Modal {
            on_dismiss: None,
            initial_focus: None,
        };
        let runtime = UiRuntime::new();
        let input = InputState::default();
        let key = CanvasInput::Keyboard {
            event: PlatformEvent::key(
                Key::Character("x".into()),
                ButtonState::Pressed,
                false,
                Modifiers::default(),
            ),
            target: id(1),
            focused_only: false,
        };
        let release = CanvasInput::Pointer {
            event: PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state: ButtonState::Released,
                position: Point::new(5.0, 5.0),
            },
            to: PointerTo::Released(Life {
                id: id(1),
                generation: 0,
            }),
        };
        let modal = InputIndex::with_scope(nodes.clone(), Some(2..3));
        for pending in [&key, &release] {
            assert_eq!(deliver_input(&modal, &runtime, &input, pending), None);
        }
        assert!(
            seen.lock().expect("nhật ký").is_empty(),
            "canvas dưới modal không nhận gì"
        );
        let open = InputIndex::with_scope(nodes, None);
        for pending in [&key, &release] {
            assert_eq!(deliver_input(&open, &runtime, &input, pending), Some(()));
        }
        assert_eq!(
            seen.lock().expect("nhật ký").len(),
            2,
            "không modal: cùng hai sự kiện tới canvas"
        );
    }
}
