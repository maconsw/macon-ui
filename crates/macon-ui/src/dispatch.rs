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
//! # Thứ tự xử lý phím
//!
//! Đích của mọi phím đang giữ, chữ đi kèm lần nhấn và yêu cầu focus đang chờ nằm trong **một** máy trạng thái,
//! [`Keyboard`] (bảng chuyển ở `//!` của `crate::keyboard`). Ở đây chỉ có cách tính đích của một lần nhấn.
//!
//! 1. **Lần nhấn** (không lặp) đi qua các bước sau, **dừng ở bước đầu tiên xử lý nó**; bước dừng cho ra đích
//!    ([`KeyDest`]) được ghi vào bảng đường phím, kể cả khi lần nhấn bị nuốt hay không ai nhận:
//!    1. [`Ui::on_key`](crate::runtime::Ui::on_key): phím tắt cấp app (ví dụ `Ctrl+Shift+P`). Chạy
//!       TRƯỚC widget đang focus, kể cả khi widget giữ mọi phím. Trả `Handled` thì dừng (đích: app).
//!    2. Hợp phím thoát focus (mặc định `Ctrl+Shift+F6`, đổi bằng `UiApp::with_focus_escape`): chuyển
//!       focus sang widget focus được kế tiếp nằm ngoài cây con của widget hiện tại (không còn thì bỏ
//!       focus). Đây là lối thoát theo WCAG 2.1.2 khi một widget giữ Tab. Dừng (đích: điều hướng).
//!    3. Widget đang focus nhận phím nếu [`KeyCapture`](crate::components::KeyCapture) của nó giữ phím
//!       đó, hoặc phím đó **không** là phím điều hướng (Tab, Escape, mũi tên, Enter, PageUp/Down,
//!       Home/End). Widget có xử lý riêng thì dùng (nút: Space kích hoạt); phím nó không xử lý thì widget
//!       "app đóng vai" (không hành vi riêng nhưng focus được, xem [`forwards_unhandled`]) chuyển tiếp cho
//!       `Ui::on_platform_event` (đích: chuyển tiếp tới widget đó; app biết đích bằng `UiCx::event_target`),
//!       còn widget có hành vi riêng (nút) nuốt (phím chữ khi nút đang focus không tới app). Dừng.
//!    4. Tab / Shift+Tab (không kèm Ctrl/Alt/Logo) đi tới / lui theo thứ tự cây trong **phạm vi focus**,
//!       quay vòng, bỏ qua widget vô hiệu. Phạm vi là cả cây, hoặc cây con của modal trên cùng (hook
//!       [`focus_scope_root`]; U-OVERLAY điền). Dừng (đích: điều hướng).
//!    5. Hành động mặc định của widget đang focus cho phím điều hướng còn lại: nút: Enter kích hoạt.
//!       Phím không ai nhận thì bị bỏ (đích: không ai).
//! 2. **Lần lặp**: `Ui::on_key` vẫn thấy trước (trả `Handled` thì dừng). Sau đó lần lặp đi tới **đích đã
//!    ghi của lần nhấn** cùng phím vật lý, không xét focus lúc nó tới: chuyển tiếp tới đúng widget đã nhận
//!    lần nhấn; đích điều hướng thì điều hướng lại (giữ Tab đi tiếp vòng focus, kể cả khi đi qua một widget giữ Tab: lần lặp
//!    không phải lần nhấn mới); mọi đích khác (nút, app, không ai) và lần lặp không có lần nhấn thì bị nuốt.
//!    Lần lặp không kích hoạt lại nút.
//! 3. **Lần nhả** đi tới đích đã ghi của lần nhấn: chuyển tiếp khi và chỉ khi lần nhấn đã được chuyển tiếp, tới
//!    đúng widget đã nhận lần nhấn (dù focus đã đổi giữa chừng, kể cả sang nút hay sang terminal khác). Lần lặp
//!    và lần nhả được ghép với lần nhấn theo **phím vật lý** (`PlatformEvent::Key::physical`), nên `Shift+1`
//!    (`"!"`) rồi thả Shift rồi nhả `"1"` vẫn là một phím (chi tiết và giới hạn ở `crate::keyboard`). Widget
//!    đích bị xoá hoặc đặt lại khi chốt một khung thì phím đang giữ gắn với nó bị quên: lần nhả bị nuốt (app
//!    đã tự bỏ widget; widget mới trùng id cũng không nhận lần nhả của lần nhấn nó chưa từng thấy). Widget chỉ
//!    mất focus, bị vô hiệu hay bị cắt mà vẫn còn trong cây thì vẫn nhận lần nhả. Mất focus cửa sổ quên hết.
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
//!   không hover, không nhấn, không focus. Khi có phạm vi modal, chỉ nút trong phạm vi được xét, phần còn lại bị chặn.
//! - Hover vào/ra cập nhật `UiRuntime::hovered`; `set_cursor` chỉ gọi khi hình đổi. Khi hover không đổi
//!   thì không cấp phát. Đang capture (kéo), hover vẫn đi theo widget dưới con trỏ (nút đang kéo hiện nhấn
//!   khi con trỏ ở trong nó, nhả khi ra ngoài); hình con trỏ theo chủ capture.
//! - Nhấn nút chính: nếu đích focus được thì nhận focus (đích không focus được, hoặc nhấn vào chỗ trống, thì
//!   không đổi focus), rồi `PointerCapture::begin`. Nhả trên đúng widget đó mà vẫn nằm trong nó là click.
//! - `click_count` dùng **hẹn giờ 500 ms** của UI (`Context` không có `now()`; hẹn nội bộ không tới app): nhấn
//!   lần nữa trên cùng widget khi hẹn còn thì đếm tiếp, quá hạn hoặc đổi widget thì về 1. "Cùng widget" là cùng
//!   **đời** (id và thế hệ): widget bị đặt lại khi chốt khung (đổi loại, hoặc tổ tiên đổi loại, kể cả khi nó giữ id và
//!   loại) là widget mới, chuỗi nhấp trên nó bị huỷ cùng hẹn giờ.
//! - Capture và dựng lại khung: khi chốt khung mà chủ capture bị vô hiệu, có vùng rỗng hoặc không còn
//!   trong chỉ mục thì capture bị huỷ và trạng thái nhấn của nó bị xoá (không thì nút bị vô hiệu hay cuộn khỏi
//!   vùng nhìn rồi bật lại/hiện lại cùng id vẫn phát thông điệp khi nhả nút chuột đã nhấn từ trước).
//! - Mất focus cửa sổ: huỷ capture, bỏ trạng thái nhấn và chuỗi nhấp. `PointerLeft` không huỷ capture; huỷ
//!   khi có lần nhấn mới mà capture còn (xem [`crate::capture`]).
//! - Nút phụ (giữa, phải...) và cuộn: thanh tab dưới con trỏ nhận nút giữa và cuộn trước (mục "Thanh tab");
//!   thanh không nhận thì tới canvas có bộ nhận đang giữ capture hoặc nằm dưới con trỏ (mục "Canvas"); không có
//!   canvas như thế thì chuyển tiếp cho app. `ModifiersChanged` luôn chuyển tiếp cho app (UI chỉ ghi lại phím bổ
//!   trợ cho sự kiện con trỏ của canvas).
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
//!   và `Scroll` tới canvas có bộ nhận đang giữ capture hoặc dưới con trỏ (không thì chuyển tiếp cho app như
//!   trước). Canvas có bộ nhận là widget tương tác (kể cả `focusable(false)`): đếm nhấp (`click_count` của
//!   `CanvasEvent::PointerButton`; nút phụ luôn là 1) và có trong `interactive_ids`; canvas chỉ có hình con trỏ thì
//!   không, như nhãn chỉ có `cursor_icon`.
//! - Phím, `TextInput` và `Ime*` mà các bước ở trên **chuyển tiếp** tới một canvas được giao cho bộ nhận của nó
//!   thay vì cho app ([`take_canvas_input`]). Canvas không có bộ nhận nuốt chúng.
//! - **Một cổng giao.** Các bước ở đây chỉ chọn đích và đổi trạng thái; chúng **không bao giờ** gọi bộ nhận. Sự kiện
//!   đầu vào của canvas được ghi thành [`CanvasInput`] (cách tìm đích) và giao ở cổng `UiApp::deliver_input`: (a) giao
//!   mọi chuyển trạng thái đang chờ, **từng cái**, mỗi cái rồi `on_message` của nó ngay, tới khi ổn định
//!   ([`next_transition`]); (b) tính lại đích theo trạng thái lúc đó; (c) gọi bộ nhận ([`deliver_input`]). Chỗ duy nhất
//!   gọi bộ nhận là `call_receiver`, chỉ hai hàm trên dẫn tới nó.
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
//!   focus ([`CanvasInput::WindowFocus`]). Sau mỗi khung dựng lại đã được vẽ: `Resized` khi cỡ do layout cấp đổi so với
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
//! - Huỷ (chỗ duy nhất: `TabPresses::cancel`): khung mới được vẽ mà vùng của đích biến mất, thanh bị gỡ, reset, vô
//!   hiệu hay có vùng rỗng, nút chính mất capture ([`frame_committed`]); mất focus cửa sổ ([`window_focus_lost`]);
//!   nhấn nút khác. Lần nhả của lần nhấn đã huỷ không kích hoạt và không tới app (bảng ở `changes/U-TABS.md`).
//! - Cuộn: con lăn trên thanh tràn cuộn dải tab (`TabBar::wheel`, hình học của khung đã vẽ, độ lệch của state) và không
//!   tới app; thanh không cuộn được (không tràn, hay đã ở đầu mút theo hướng đó) thì sự kiện đi tiếp cho app.
//! - Bàn phím (thanh đang focus): ←/→, Home/End, Enter (phím điều hướng: bước 1.5) và Space, Delete (bước 1.3) theo
//!   `TabBar::key`; phím khác bị thanh nuốt như với nút. Lần lặp của phím đã được thanh xử lý bị nuốt (không chọn
//!   tiếp khi giữ phím mũi tên). Phím không phụ thuộc hình học hay hover: `TabBar` của chỉ mục là cây của chính khung đã
//!   vẽ (chỉ mục và khung được thay trong cùng một `RedrawRequested`).
//! - Tab chọn nằm trong dải đã vẽ: khi dựng khung, [`settle_tabs`] đưa tab chọn vào dải (`TabStrip::reveal`) trừ khi
//!   độ lệch hiện tại là lựa chọn của người dùng (chi tiết ở hàm).
//!
//! # Widget có vùng rỗng
//!
//! Widget có **vùng thấy được rỗng** là widget mà `rect` giao `clip` (chỉ `rect` nếu không bị cắt) rộng hoặc cao
//! bằng 0 (hoặc không hữu hạn): hoặc `rect` đã có một chiều bằng 0 (kể cả không có `clip`, kể cả viewport 0),
//! hoặc `rect` bị cắt hoàn toàn (ví dụ nút cuộn khỏi vùng nhìn của `ScrollView`). Vùng rỗng không có chỗ để
//! trỏ vào, nên cả hai trường hợp cùng một chính sách: không bấm được (hit-test; `Rect::contains` đã loại
//! `rect` kích thước 0), **không vào thứ tự focus** (Tab/Shift+Tab, `UiCx::focus`, `focus_next`/`focus_prev`,
//! thoát focus) nên không nhận Enter/Space, và không có trong `interactive_ids`.
//! Widget đang focus mà có vùng rỗng ở khung mới thì **mất focus** (như khi bị vô hiệu: `settle_focus`);
//! vùng hiện lại thì focus được lại nhưng không tự lấy lại focus. Tương tự, widget đang giữ pointer capture (nút
//! đang được nhấn chuột) mà có vùng rỗng ở một khung thì **mất capture** và trạng thái nhấn (`settle_capture`):
//! hiện lại trước lúc nhả cũng không phát click. Widget cắt một phần (còn vùng thấy được) vẫn đủ điều kiện. Chính sách
//! này tạm đủ khi chưa có cuộn bằng tay: khi U7 cho `ScrollView` cuộn được, focus bằng phím phải cuộn để hiện
//! đích (WCAG 2.4.7 và 2.4.11) và chính sách này cần xét lại.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::time::Duration;

use crate::app::UiHost;
use crate::components::{Element, ElementKind, KeyCapture};
use crate::engine::Error;
use crate::engine::geometry::{Point, Rect};
use crate::engine::input::{
    ButtonState, CursorIcon, Key, Modifiers, NamedKey, PhysicalKey, PointerButton, ScrollDelta,
};
use crate::engine::platform::PlatformEvent;
use crate::engine::scheduler::TimerId;
use crate::id::WidgetId;
use crate::keyboard::{KeyDest, Keyboard};
use crate::layouts::LayoutTree;
use crate::runtime::{UiRuntime, resolve_elements};
use crate::shortcuts::KeyChord;
use crate::themes::Theme;
use crate::widgets::canvas::{Canvas, CanvasEvent, EventCtx, Life, ime_area_absolute, translate};
use crate::widgets::tabs::{TabBar, TabFrame, TabFrames, TabHit, TabResponse, TabTarget};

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
    /// Canvas: sự kiện đi tới bộ nhận của nó (mục "Canvas" ở `//!`).
    Canvas(Canvas<Msg>),
    /// Thanh tab: nhấp, nút giữa, con lăn và phím theo các hàm thuần của `TabBar` (mục "Thanh tab" ở `//!`).
    /// Là bản sao của thanh trong cây (O(số tab) mỗi lần dựng khung, cùng bậc với `view` dựng thanh).
    TabBar(Box<TabBar<Msg>>),
}

/// Không có nhánh `_`: thêm biến thể mới ở `ElementKind` phải thêm nhánh ở đây (quy tắc điểm nối).
fn behavior_of<Msg: Clone>(kind: &ElementKind<Msg>) -> Behavior<Msg> {
    match kind {
        ElementKind::Button { on_press, .. } => Behavior::Button {
            on_press: on_press.clone(),
        },
        ElementKind::TabBar(bar) => Behavior::TabBar(Box::new(bar.clone())),
        ElementKind::Label { .. }
        | ElementKind::Panel
        | ElementKind::Row
        | ElementKind::Column
        | ElementKind::Stack
        | ElementKind::ScrollView => Behavior::Inert,
        ElementKind::Canvas { canvas } => Behavior::Canvas(canvas.clone()),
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
    #[cfg_attr(not(test), allow(dead_code))]
    // Phạm vi modal (U-OVERLAY) dùng qua `focus_scope_root`.
    pub end: usize,
    depth: usize,
    rect: Rect,
    clip: Option<Rect>,
    pub behavior: Behavior<Msg>,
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
    /// Vùng thấy được rỗng (`LayoutNode::visible_rect` rộng hoặc cao 0, hoặc không hữu hạn): do `rect` có một
    /// chiều bằng 0, hoặc `rect` bị cắt hoàn toàn. Không bấm được, không vào thứ tự focus, không nhận
    /// Enter/Space (xem `//!`).
    empty: bool,
}

impl<Msg> InputNode<Msg> {
    fn contains(&self, p: Point) -> bool {
        self.rect.contains(p) && self.clip.is_none_or(|c| c.contains(p))
    }
}

/// Hook phạm vi focus: chỉ số của modal trên cùng, nếu có. Hiện chưa có modal nên luôn `None` (phạm vi là cả
/// cây). U-OVERLAY điền: Tab/Shift+Tab, hit-test và `UiCx::focus` chỉ xét cây con của nút này.
fn focus_scope_root<Msg>(nodes: &[InputNode<Msg>]) -> Option<usize> {
    let _ = nodes;
    None
}

/// Thứ tự focus (duyệt trước, chỉ widget focus được trong phạm vi) của một khung. Yêu cầu focus đang chờ
/// không nằm ở đây mà ở [`Keyboard`] (sống qua các khung, có một chủ).
#[derive(Debug, Clone, Default)]
pub(crate) struct FocusIndex {
    order: Vec<WidgetId>,
}

impl FocusIndex {
    pub fn contains(&self, id: &WidgetId) -> bool {
        self.order.contains(id)
    }

    /// Widget kế tiếp (hoặc trước đó) theo thứ tự cây, quay vòng. Không có `current` (hoặc nằm ngoài phạm vi):
    /// tiến thì lấy đầu, lùi thì lấy cuối.
    pub fn step(&self, current: Option<&WidgetId>, backwards: bool) -> Option<&WidgetId> {
        let n = self.order.len();
        if n == 0 {
            return None;
        }
        let pos = current.and_then(|c| self.order.iter().position(|id| id == c));
        let next = match (pos, backwards) {
            (Some(p), false) => (p + 1) % n,
            (Some(p), true) => (p + n - 1) % n,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        self.order.get(next)
    }

    /// Widget focus được kế tiếp nằm ngoài cây con của `current` (quay vòng); `None` nếu không còn ai khác.
    pub fn skip_subtree(&self, current: &WidgetId) -> Option<&WidgetId> {
        let n = self.order.len();
        let Some(pos) = self.order.iter().position(|id| id == current) else {
            return self.step(Some(current), false);
        };
        (1..n)
            .map(|k| &self.order[(pos + k) % n])
            .find(|candidate| !candidate.is_descendant_of(current))
    }
}

/// Chỉ mục input của một khung đã dựng: dựng cùng lúc với layout, thay thế cùng lúc.
#[derive(Debug, Clone)]
pub(crate) struct InputIndex<Msg> {
    pub nodes: Vec<InputNode<Msg>>,
    by_id: HashMap<WidgetId, usize>,
    pub focus: FocusIndex,
    scope: Option<Range<usize>>,
}

impl<Msg> Default for InputIndex<Msg> {
    fn default() -> Self {
        Self {
            nodes: Vec::new(),
            by_id: HashMap::new(),
            focus: FocusIndex::default(),
            scope: None,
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
        let mut open: Vec<usize> = Vec::new();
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
            let (rect, clip, empty) =
                layout
                    .get(&id)
                    .map_or((Rect::default(), None, false), |node| {
                        let visible = node.visible_rect().size;
                        // `!(rộng > 0 && cao > 0)` chứ không phải `rộng <= 0 || cao <= 0`: NaN cũng là rỗng.
                        // Không xét `clip`: `rect` kích thước 0 mà không bị cắt cũng là vùng rỗng.
                        let empty = !(visible.width > 0.0 && visible.height > 0.0);
                        (node.rect, node.clip, empty)
                    });
            let behavior = behavior_of(element.kind());
            let focusable = element.is_focusable() && !empty;
            let props = element.interaction_props();
            // Nhận nút chính và phát gì đó: nút bấm, thanh tab, và canvas có bộ nhận (kể cả `focusable(false)`).
            // Canvas chỉ có hình con trỏ thì không, như nhãn chỉ có `cursor_icon`.
            let clickable = match &behavior {
                Behavior::Button { .. } | Behavior::TabBar(_) => true,
                Behavior::Canvas(canvas) => canvas.on_event.is_some(),
                Behavior::Inert => false,
            };
            let interactive = clickable || focusable;
            // Mặc định của loại widget: nút và thanh tab là bàn tay; canvas theo `Canvas::cursor`, giữ thêm phím của
            // `Canvas::key_capture`, và là đích con trỏ khi có bộ nhận hoặc hình con trỏ riêng.
            let (default_cursor, kind_capture, kind_target) = match &behavior {
                Behavior::Button { .. } | Behavior::TabBar(_) => {
                    (CursorIcon::Pointer, KeyCapture::NONE, false)
                }
                Behavior::Canvas(canvas) => (
                    canvas.cursor,
                    canvas.key_capture,
                    canvas.on_event.is_some() || canvas.cursor != CursorIcon::Default,
                ),
                Behavior::Inert => (CursorIcon::Default, KeyCapture::NONE, false),
            };
            nodes.push(InputNode {
                generation: runtime.generation(&id).unwrap_or(0),
                id,
                parent,
                end: 0,
                depth,
                rect,
                clip,
                behavior,
                disabled: element.is_disabled(),
                focusable,
                capture: props.key_capture.union(kind_capture),
                cursor: props.cursor.unwrap_or(default_cursor),
                target: interactive || props.cursor.is_some() || kind_target,
                interactive,
                empty,
            });
        }
        let len = nodes.len();
        for top in open {
            nodes[top].end = len;
        }
        let scope = focus_scope_root(&nodes).map(|root| root..nodes[root].end);
        Self::with_scope(nodes, scope)
    }
}

/// Thứ tự focus: widget focus được (duyệt trước) trong phạm vi `scope` (`None`: cả cây). Hàm thuần để test
/// phạm vi modal khi [`focus_scope_root`] còn luôn trả `None` (U-OVERLAY điền).
fn focus_order<Msg>(nodes: &[InputNode<Msg>], scope: Option<&Range<usize>>) -> Vec<WidgetId> {
    let range = scope.cloned().unwrap_or(0..nodes.len());
    nodes[range]
        .iter()
        .filter(|node| node.focusable)
        .map(|node| node.id.clone())
        .collect()
}

impl<Msg> InputIndex<Msg> {
    /// Chỉ mục từ các nút đã dựng và phạm vi focus (`None`: cả cây). `build` truyền phạm vi của
    /// [`focus_scope_root`]; test truyền phạm vi tuỳ ý.
    fn with_scope(nodes: Vec<InputNode<Msg>>, scope: Option<Range<usize>>) -> Self {
        let order = focus_order(&nodes, scope.as_ref());
        let by_id = nodes
            .iter()
            .enumerate()
            .map(|(i, node)| (node.id.clone(), i))
            .collect();
        Self {
            nodes,
            by_id,
            focus: FocusIndex { order },
            scope,
        }
    }

    /// Nút của widget `id`.
    pub fn node(&self, id: &WidgetId) -> Option<&InputNode<Msg>> {
        self.by_id.get(id).map(|&i| &self.nodes[i])
    }

    fn range(&self) -> Range<usize> {
        self.scope.clone().unwrap_or(0..self.nodes.len())
    }

    /// Đích con trỏ tại `p`: nút trên cùng chứa `p` (theo thứ tự vẽ ngược, trong phạm vi), rồi leo lên nút
    /// bấm được gần nhất. `None` nếu không có.
    pub fn hit(&self, p: Point) -> Option<&InputNode<Msg>> {
        let range = self.range();
        let lo = range.start;
        let top = range.rev().find(|&i| self.nodes[i].contains(p))?;
        let mut current = Some(top);
        while let Some(i) = current {
            let node = &self.nodes[i];
            if node.target {
                return Some(node);
            }
            current = node.parent.filter(|&parent| parent >= lo);
        }
        None
    }

    /// Mọi widget nhận click hoặc focus (không vô hiệu, không có vùng rỗng), theo thứ tự cây. Nhãn chỉ có
    /// `cursor_icon` không tính.
    pub fn interactive_ids(&self) -> Vec<WidgetId> {
        self.nodes
            .iter()
            .filter(|n| n.interactive && !n.disabled && !n.empty)
            .map(|n| n.id.clone())
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// Trạng thái input của UiApp
// ---------------------------------------------------------------------------------------------

/// Trạng thái input của **cửa sổ** (không theo widget): vị trí con trỏ, hình con trỏ đã đặt cho host, hợp phím
/// thoát, máy trạng thái bàn phím, phím bổ trợ và vùng IME host đang giữ. Trạng thái theo đời canvas (đã báo, chuỗi
/// nhấp, cỡ, vùng IME canvas muốn báo, bộ nhớ đệm) nằm ở `CanvasLife` trong runtime, không ở đây.
#[derive(Debug, Clone)]
pub(crate) struct InputState {
    pointer: Option<Point>,
    cursor: CursorIcon,
    pub focus_escape: Option<KeyChord>,
    /// Đích của phím đang giữ, chữ chờ và focus đang chờ (xem `crate::keyboard`).
    pub keyboard: Keyboard,
    /// Phím bổ trợ đang giữ (từ `ModifiersChanged`), cho sự kiện con trỏ của canvas.
    modifiers: Modifiers,
    /// Vùng IME cuối cùng **thực sự gửi cho host** (không kể ai gửi: app qua `UiCx` hay canvas đang focus). Một
    /// trạng thái chung để hai bên không lừa nhau rằng host đã giữ vùng mình (xem [`report_ime_area`]).
    pub ime_area: Option<Rect>,
    /// Lần nhấn nút chính và nút giữa đang giữ trên thanh tab (máy trạng thái ở [`TabPresses`]).
    presses: TabPresses,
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
///   ([`window_focus_lost`]); nhấn nút khác.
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

impl Default for InputState {
    fn default() -> Self {
        Self {
            pointer: None,
            cursor: CursorIcon::Default,
            focus_escape: KeyChord::parse(DEFAULT_FOCUS_ESCAPE).ok(),
            keyboard: Keyboard::default(),
            modifiers: Modifiers::default(),
            ime_area: None,
            presses: TabPresses::default(),
            sizes: None,
        }
    }
}

impl InputState {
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

/// Mọi thứ một bước xử lý input cần. Dựng tại chỗ từ các trường rời của `UiApp` để mượn tách nhau.
pub(crate) struct Env<'a, Msg> {
    pub index: &'a InputIndex<Msg>,
    pub runtime: &'a mut UiRuntime,
    pub input: &'a mut InputState,
    pub host: &'a mut dyn UiHost,
    pub ui_timers: &'a mut HashSet<TimerId>,
    /// Khung đã vẽ của các thanh tab (lần vẽ cuối): nguồn duy nhất cho hit-test của thanh tab.
    pub frames: &'a TabFrames,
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

/// Sau khi dựng khung: thực hiện `UiCx::focus` đang chờ (`wanted`, đã lấy khỏi [`Keyboard`]) nếu widget đã
/// xuất hiện, và bỏ focus nếu widget đang focus không còn focus được (bị xóa thì `reconcile` đã bỏ; ở đây là
/// trường hợp vô hiệu, đổi cờ `focusable`, hoặc ra khỏi phạm vi).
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

/// Đường đổi focus do người dùng (nhấp, Tab, hợp phím thoát): huỷ yêu cầu focus đang chờ rồi đặt focus.
fn user_focus<Msg>(env: &mut Env<'_, Msg>, id: Option<WidgetId>) {
    env.input.keyboard.pending_focus.cancel();
    apply_focus(env.runtime, env.host, id);
}

/// Hợp phím thoát focus: sang widget focus được kế tiếp ngoài cây con của widget hiện tại, hoặc bỏ focus.
fn escape_focus<Msg>(env: &mut Env<'_, Msg>) {
    let focus = &env.index.focus;
    let target = match env.runtime.focused() {
        None => focus.step(None, false),
        Some(current) => focus.skip_subtree(current),
    }
    .cloned();
    user_focus(env, target);
}

/// Tab / Shift+Tab: widget kế tiếp (hoặc trước đó) trong phạm vi focus. Không có widget focus được thì focus
/// giữ nguyên, nhưng yêu cầu đang chờ vẫn bị huỷ (người dùng đã điều hướng).
fn tab_focus<Msg>(env: &mut Env<'_, Msg>, backwards: bool) {
    let next = env
        .index
        .focus
        .step(env.runtime.focused(), backwards)
        .cloned();
    match next {
        Some(next) => user_focus(env, Some(next)),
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
    let under = input
        .pointer
        .and_then(|p| index.hit(p))
        .filter(|node| !node.disabled);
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
        let inside = under_id == Some(&owner.id);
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

/// `PointerMoved` (`event`): hover; chuyển trạng thái của canvas (cổng) rồi `PointerMoved` cục bộ cho canvas giữ
/// capture hoặc đang hover lúc giao.
pub(crate) fn pointer_moved<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    position: Point,
) -> Routed<Msg> {
    env.input.pointer = Some(position);
    sync_and_redraw(env);
    Routed::consumed().with_canvas(CanvasInput::Pointer {
        event: event.clone(),
        to: PointerTo::Hover,
    })
}

/// `PointerLeft`: bỏ hover (canvas vừa hover nhận `PointerLeft` ở lần settle của cổng); capture giữ nguyên.
pub(crate) fn pointer_left<Msg: Clone>(env: &mut Env<'_, Msg>) -> Routed<Msg> {
    env.input.pointer = None;
    sync_and_redraw(env);
    Routed::consumed()
}

/// `PointerButton` (`event`): nút chính được xử lý ở đây, nút giữa trên thanh tab ở [`middle_button`]; nút phụ mà
/// thanh tab không nhận tới canvas có bộ nhận (chủ capture hoặc dưới con trỏ), không có thì chuyển tiếp cho app. Lần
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
        return if untaken(&routed) {
            secondary_to_canvas(env, event, position)
        } else {
            routed
        };
    }
    if button != PointerButton::Primary {
        if state == ButtonState::Pressed {
            env.input.presses.cancel_all();
        }
        return secondary_to_canvas(env, event, position);
    }
    env.input.pointer = Some(position);
    match state {
        ButtonState::Pressed => press(env, event, position),
        ButtonState::Released => release(env, event, position),
    }
}

/// `Scroll` (`event`, `delta`): thanh tab dưới con trỏ cuộn dải tab nếu cuộn được ([`tab_scroll`]); không thì tới
/// canvas có bộ nhận (chủ capture hoặc dưới con trỏ); không có thì chuyển tiếp cho app (widget khác chưa cuộn, U7).
pub(crate) fn scroll<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    delta: ScrollDelta,
    position: Point,
) -> Routed<Msg> {
    let routed = tab_scroll(env, delta, position);
    if untaken(&routed) {
        secondary_to_canvas(env, event, position)
    } else {
        routed
    }
}

/// Nút phụ hay cuộn (`event`) mà thanh tab không nhận: tới canvas có bộ nhận (chủ capture hoặc dưới con trỏ), không
/// có thì chuyển tiếp cho app. Có canvas hay không quyết định việc chuyển tiếp nên được xét ở đây; cổng tính lại đích
/// lúc giao theo cùng quy tắc (`PointerTo::Listening`).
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

fn cancel_ui_timer<Msg>(env: &mut Env<'_, Msg>, timer: TimerId) {
    if env.ui_timers.remove(&timer) {
        env.host.cancel_timer(timer);
    }
}

fn drop_click<Msg>(env: &mut Env<'_, Msg>) {
    if let Some(timer) = env.runtime.canvas_life_mut().drop_chain() {
        cancel_ui_timer(env, timer);
    }
}

/// Ghi một lần nhấn trên đời `target`: đếm tiếp nếu cùng **đời** (id và thế hệ) và hẹn còn, không thì về 1; hẹn
/// lại 500 ms. Widget bị đặt lại cùng id là đời mới, nên lần nhấn đầu trên nó là lần 1.
fn register_click<Msg>(env: &mut Env<'_, Msg>, target: Life) {
    let (count, previous) = env.runtime.canvas_life_mut().press_on(&target);
    if let Some(timer) = previous {
        cancel_ui_timer(env, timer);
    }
    // Hết ngân sách hẹn giờ thì thôi: lần nhấn kế tiếp tính lại từ 1.
    if let Ok(timer) = env.host.set_timer_after(DOUBLE_CLICK) {
        env.ui_timers.insert(timer);
        env.runtime
            .canvas_life_mut()
            .open_chain(target, count, timer);
    }
}

fn press<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    position: Point,
) -> Routed<Msg> {
    let index = env.index;
    let mut changed = false;
    // Lần nhả trước bị mất (nhả ngoài cửa sổ): bỏ capture cũ trước khi bắt đầu cái mới.
    let stale = env.runtime.capture_mut().press_while_captured();
    if let Some(stale) = &stale {
        changed |= set_pressed(env.runtime, stale, false);
    }
    let hit = index.hit(position).filter(|node| !node.disabled);
    // Thanh tab: đích (loại vùng, khoá tab) đọc từ **khung đã vẽ**, không tính lại từ state (hover, độ lệch) có thể
    // đã đi trước hình trên màn hình. Nhấn nút chính là "nhấn nút khác" với lần nhấn giữa đang giữ.
    let armed = hit.and_then(|node| match &node.behavior {
        Behavior::TabBar(_) => env
            .frames
            .get(&node.id)
            .and_then(|frame| frame.target_at(position))
            .map(|target| (node.id.clone(), target)),
        Behavior::Inert | Behavior::Button { .. } | Behavior::Canvas(_) => None,
    });
    env.input.presses.cancel(TabButton::Middle);
    env.input.presses.press(TabButton::Primary, armed);
    match hit {
        None => drop_click(env),
        Some(node) => {
            // Chỉ widget tương tác (nút, widget focus được, canvas có bộ nhận) mới đếm nhấp; đích chỉ có hình con trỏ
            // thì cắt chuỗi nhấp.
            if node.interactive {
                register_click(env, life_of_node(node));
            } else {
                drop_click(env);
            }
            if node.focusable {
                user_focus(env, Some(node.id.clone()));
            }
            // Vừa bỏ capture cũ nên `begin` không thể lỗi; nếu lỗi thì bỏ qua, không có gì để nhấn.
            if env.runtime.capture_mut().begin(node.id.clone()).is_ok() {
                changed |= set_pressed(env.runtime, &node.id, true);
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
    Routed::consumed().with_canvas(CanvasInput::Pointer {
        event: event.clone(),
        to: PointerTo::Captor,
    })
}

fn release<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    event: &PlatformEvent,
    position: Point,
) -> Routed<Msg> {
    let index = env.index;
    let tab_press = env.input.presses.release(TabButton::Primary);
    let Some(owner) = env.runtime.capture().owner().cloned() else {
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
    // Click: nhả trên đúng chủ capture và vẫn ở trong nó.
    let clicked = index
        .hit(position)
        .filter(|node| !node.disabled && node.id == owner);
    let activated = match clicked {
        None => Vec::new(),
        Some(node) => match &node.behavior {
            Behavior::TabBar(bar) => tab_click(env, node, bar, position, tab_press),
            Behavior::Inert | Behavior::Button { .. } | Behavior::Canvas(_) => {
                activation_messages(node)
            }
        },
    };
    // Luôn vẽ lại: trạng thái nhấn vừa đổi (và độ lệch cuộn nếu vừa bấm nút cuộn của thanh tab).
    sync_pointer(index, env.runtime, env.input, env.host, env.frames, true);
    env.host.request_redraw();
    // Cổng: chuyển trạng thái, rồi thông điệp kích hoạt (nút, thanh tab), rồi lần nhả cho canvas vừa nhả capture, kể cả
    // khi con trỏ đã ra ngoài nó.
    let routed = Routed::messages(activated);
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
                let scroll = scroll_offset(runtime, &node.id);
                TabFrame::compute(bar, node.rect, node.clip, scroll, None, theme, scale)
                    .tab_at(p)
                    .map(|t| t.index)
            }
            Behavior::Inert | Behavior::Button { .. } | Behavior::Canvas(_) => None,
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
    let bar_under = index
        .hit(position)
        .filter(|node| !node.disabled && matches!(node.behavior, Behavior::TabBar(_)));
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

/// Phần thanh tab của `Scroll` (con lăn, bàn di): thanh tab dưới con trỏ cuộn dải tab nếu cuộn được theo hướng đó;
/// không thì trả "chuyển tiếp" để [`scroll`] xét canvas rồi app. Hình học lấy từ khung đã vẽ, độ lệch từ state (các bước cuộn
/// liên tiếp trước khung kế tiếp cộng dồn).
fn tab_scroll<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    delta: ScrollDelta,
    position: Point,
) -> Routed<Msg> {
    let index = env.index;
    let Some(node) = index.hit(position).filter(|node| !node.disabled) else {
        return Routed::forward();
    };
    let Behavior::TabBar(bar) = &node.behavior else {
        return Routed::forward();
    };
    let Some(frame) = env.frames.get(&node.id) else {
        return Routed::forward();
    };
    let strip = frame.strip.rescrolled(scroll_offset(env.runtime, &node.id));
    match bar.wheel(&strip, delta) {
        TabResponse::Scroll(offset) => {
            if env.runtime.set_scroll_offset(&node.id, offset) {
                env.host.request_redraw();
            }
            // Dải tab vừa trượt dưới con trỏ đứng yên: khung kế tiếp tính lại tab hover theo vị trí của sự kiện.
            env.input.pointer = Some(position);
            sync_and_redraw(env);
            Routed::consumed()
        }
        TabResponse::Ignored | TabResponse::Select { .. } | TabResponse::Close { .. } => {
            Routed::forward()
        }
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

/// Thông điệp phát ra khi kích hoạt widget (nhấp hoặc phím).
fn activation_messages<Msg: Clone>(node: &InputNode<Msg>) -> Vec<Msg> {
    match &node.behavior {
        Behavior::Button { on_press } => on_press.iter().cloned().collect(),
        // Nhấp vào thanh tab phụ thuộc vị trí (`tab_click`); phím đi qua `key_action`.
        Behavior::TabBar(_) | Behavior::Inert | Behavior::Canvas(_) => Vec::new(),
    }
}

/// `FocusChanged(false)`: huỷ capture, bỏ trạng thái nhấn và chuỗi nhấp. Lần nhấn thanh tab đang giữ bị **huỷ**, không
/// bị quên: lần nhả tới sau (nếu có) bị nuốt vì app chưa từng thấy lần nhấn (Codex tabs-r3 #3).
pub(crate) fn window_focus_lost<Msg>(env: &mut Env<'_, Msg>) {
    if let Some(owner) = env.runtime.capture_mut().window_focus_lost() {
        set_pressed(env.runtime, &owner, false);
    }
    drop_click(env);
    env.input.presses.cancel_all();
    // Lần nhả của các phím đang giữ có thể không bao giờ tới; yêu cầu focus đang chờ cũng bị huỷ.
    env.input.keyboard.window_focus_lost();
}

/// Sau khi dựng khung: chủ capture phải còn trong chỉ mục, không bị vô hiệu và không có vùng rỗng, không
/// thì capture bị huỷ và trạng thái nhấn của nó bị xoá. Nếu không, nút bị vô hiệu (hay cuộn khỏi vùng nhìn) rồi
/// bật lại (hiện lại) cùng id (reconcile giữ state vì id và loại không đổi) vẫn phát thông điệp khi nhả nút
/// chuột đã nhấn từ trước. Vùng rỗng (kể cả bị cắt hoàn toàn) được coi như không còn tương tác được, cùng chính sách với focus
/// (mục "Widget có vùng rỗng" ở `//!`); cắt một phần thì capture giữ nguyên.
pub(crate) fn settle_capture<Msg>(index: &InputIndex<Msg>, runtime: &mut UiRuntime) {
    let Some(owner) = runtime.capture().owner().cloned() else {
        return;
    };
    if index
        .node(&owner)
        .is_none_or(|node| node.disabled || node.empty)
    {
        runtime.capture_mut().release(&owner);
        set_pressed(runtime, &owner, false);
    }
}

/// Sau mỗi lần vẽ (một khung mới được chốt, `frames` là khung vừa vẽ, `gone` là các widget bị gỡ hoặc reset ở lần dựng
/// của khung này, rỗng nếu không dựng lại): lần nhấn đang giữ trên một thanh tab bị **huỷ** ([`TabPresses::cancel`])
/// nếu thanh bị gỡ, bị reset, bị vô hiệu hay có vùng rỗng, nếu khung mới không còn vùng của đích (cùng loại, cùng khoá:
/// tab bị xoá hay cuộn khuất, nút đóng thôi hiện, nút cuộn hết dùng được hay bị clip cắt), hoặc (nút chính) thanh không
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
                && frames.get(bar).is_some_and(|frame| frame.has(target))
                && (button == TabButton::Middle || runtime.capture().owner() == Some(bar))
        });
        if usable == Some(false) {
            input.presses.cancel(button);
        }
    }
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
            matches!(key, Key::Named(NamedKey::Enter | NamedKey::Space)) && is_plain(modifiers)
        }
        Behavior::TabBar(bar) => !matches!(bar.key(key, &modifiers), TabResponse::Ignored),
        // Canvas không tự xử lý phím: phím tới nó được chuyển tiếp rồi giao cho bộ nhận qua cổng (`take_canvas_input`).
        Behavior::Inert | Behavior::Canvas(_) => false,
    }
}

/// Widget có chuyển tiếp cho app phím/chữ/IME mà nó không tự xử lý không? Chỉ widget "app đóng vai" (không có
/// hành vi riêng, nhưng focus được) mới chuyển tiếp. Widget có hành vi riêng (nút) nuốt: nếu không thì
/// Space kích hoạt nút sẽ để lại `TextInput(" ")` tới app, và chữ gõ khi nút đang focus sẽ tới app mà app
/// không biết đích. Không có nhánh `_`: widget mới phải chọn.
fn forwards_unhandled<Msg>(node: &InputNode<Msg>) -> bool {
    match &node.behavior {
        // Canvas: "chuyển tiếp" tới chính nó, `take_canvas_input` đổi thành sự kiện chờ giao cho canvas.
        Behavior::Inert | Behavior::Canvas(_) => true,
        Behavior::Button { .. } | Behavior::TabBar(_) => false,
    }
}

/// Hành động mặc định của widget cho một lần nhấn phím (không lặp): `Some(thông điệp)` nếu widget đã xử lý (có
/// thể rỗng). Lần lặp không bao giờ tới đây (nó theo bảng đường phím), nên không kích hoạt lại.
fn key_action<Msg: Clone>(
    node: &InputNode<Msg>,
    key: &Key,
    modifiers: Modifiers,
) -> Option<Vec<Msg>> {
    if !handles_key(node, key, modifiers) {
        return None;
    }
    Some(match &node.behavior {
        Behavior::TabBar(bar) => match bar.key(key, &modifiers) {
            TabResponse::Select { msg, .. } | TabResponse::Close { msg, .. } => vec![msg],
            TabResponse::Scroll(_) | TabResponse::Ignored => Vec::new(),
        },
        Behavior::Button { .. } | Behavior::Inert | Behavior::Canvas(_) => {
            activation_messages(node)
        }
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
    // 1.3: widget đang focus nhận phím nó giữ, và mọi phím không phải phím điều hướng.
    if let Some(node) = focused
        && (node.capture.holds(key) || !KeyCapture::is_navigation(key))
    {
        let id = node.id.clone();
        return match key_action(node, key, modifiers) {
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
    // 1.5: hành động mặc định của widget đang focus (nút: Enter).
    if let Some(node) = focused
        && let Some(messages) = key_action(node, key, modifiers)
    {
        return (KeyDest::Widget(node.id.clone()), Routed::messages(messages));
    }
    (KeyDest::Nobody, Routed::consumed())
}

/// Bước 2 cho một lần lặp có đích `dest` (tra từ bảng): chuyển tiếp tới đúng widget đã nhận lần nhấn, điều
/// hướng lại nếu lần nhấn đã điều hướng, còn lại nuốt (không kích hoạt lại nút).
fn route_key_repeat<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    key: &Key,
    modifiers: Modifiers,
    dest: &KeyDest,
) -> Routed<Msg> {
    match dest {
        KeyDest::Forward(target) => Routed::forward_to(target.clone()),
        KeyDest::Navigation => {
            if escape_chord(env, key, modifiers) {
                escape_focus(env);
            } else if is_tab(key, modifiers) {
                tab_focus(env, modifiers.shift);
            }
            Routed::consumed()
        }
        KeyDest::Widget(_) | KeyDest::App | KeyDest::Nobody => Routed::consumed(),
    }
}

fn escape_chord<Msg>(env: &Env<'_, Msg>, key: &Key, modifiers: Modifiers) -> bool {
    env.input
        .focus_escape
        .as_ref()
        .is_some_and(|chord| chord.matches(key, modifiers))
}

/// Tab / Shift+Tab không kèm Ctrl/Alt/Logo.
fn is_tab(key: &Key, modifiers: Modifiers) -> bool {
    matches!(key, Key::Named(NamedKey::Tab)) && is_plain(modifiers)
}

/// Phím được nhả: tới đích đã ghi của lần nhấn cùng phím vật lý (bước 3). Chỉ được chuyển tiếp nếu lần nhấn đã
/// được chuyển tiếp, và tới đúng widget đó, không theo focus lúc nhả.
pub(crate) fn key_released<Msg>(
    env: &mut Env<'_, Msg>,
    key: &Key,
    physical: PhysicalKey,
) -> Routed<Msg> {
    match env.input.keyboard.released(physical, key) {
        KeyDest::Forward(target) => Routed::forward_to(target),
        KeyDest::Widget(_) | KeyDest::App | KeyDest::Navigation | KeyDest::Nobody => {
            Routed::consumed()
        }
    }
}

/// `TextInput` (bước 4): chữ của lần nhấn vừa rồi đi theo đích của lần nhấn đó (chỉ đích chuyển tiếp nhận);
/// văn bản độc lập (ô văn bản rỗng: dán, IME chốt chữ) như [`ime_to_focused`].
pub(crate) fn text_input<Msg>(env: &mut Env<'_, Msg>) -> Routed<Msg> {
    match env.input.keyboard.take_text() {
        Some(KeyDest::Forward(target)) => Routed::forward_to(target),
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
        Behavior::Inert | Behavior::Button { .. } | Behavior::TabBar(_) => true,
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
        Behavior::Inert | Behavior::Button { .. } | Behavior::TabBar(_) => None,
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

/// Canvas **có bộ nhận** nhận nút phụ và `Scroll` tại `position`: chủ capture, không có capture thì đích con
/// trỏ (không vô hiệu) dưới `position`.
fn listening_canvas<Msg>(
    index: &InputIndex<Msg>,
    runtime: &UiRuntime,
    position: Point,
) -> Option<WidgetId> {
    let id = match runtime.capture().owner() {
        Some(owner) => owner,
        None => &index.hit(position).filter(|node| !node.disabled)?.id,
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
/// nút đầu tiên chưa xét. `UiApp` đặt giá trị này **sau khi** khung dựng lại đã được vẽ (`draw`), nên `Resized` không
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

/// Sự kiện chờ giao cho canvas của một bước định tuyến (lấy ra khỏi `routed`): sự kiện con trỏ bước đó đã ghi, hoặc
/// phím, `TextInput`, `Ime*` mà các bước phím đã **chuyển tiếp** tới một canvas (khi đó sự kiện không tới app nữa).
/// Đích khác giữ nguyên.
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
        .filter(|id| routed.forward && is_canvas(index, id))?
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
            }?;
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
            let valid = !*focused_only
                || focused_node(index, runtime)
                    .is_some_and(|node| node.id == *target && ready_for_keys(runtime, node));
            valid
                .then(|| translate_to(index, target, event, true, input.modifiers, 0))
                .flatten()
        }
        CanvasInput::WindowFocus(window_focused) => {
            let life = runtime.canvas_life().seen.focus.as_ref()?;
            emit_life(index, None, life, CanvasEvent::WindowFocus(*window_focused))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::geometry::Size;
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
            clip: None,
            behavior: Behavior::Inert,
            disabled: false,
            focusable,
            capture: KeyCapture::NONE,
            cursor: CursorIcon::Default,
            target: focusable,
            interactive: focusable,
            empty: false,
        }
    }

    fn focus_of(ids: &[usize]) -> FocusIndex {
        FocusIndex {
            order: ids.iter().map(|&i| id(i)).collect(),
        }
    }

    #[test]
    fn step_cycles_forward_and_backward() {
        let f = focus_of(&[1, 2, 3]);
        assert_eq!(f.step(None, false), Some(&id(1)));
        assert_eq!(f.step(None, true), Some(&id(3)));
        assert_eq!(f.step(Some(&id(3)), false), Some(&id(1)), "quay vòng");
        assert_eq!(f.step(Some(&id(1)), true), Some(&id(3)), "quay vòng lùi");
        assert_eq!(f.step(Some(&id(2)), false), Some(&id(3)));
        assert_eq!(
            f.step(Some(&id(9)), false),
            Some(&id(1)),
            "ngoài phạm vi: về đầu"
        );
        assert_eq!(focus_of(&[]).step(None, false), None);
    }

    #[test]
    fn skip_subtree_jumps_over_descendants_and_ends_in_none_when_alone() {
        let parent = id(1);
        let child = parent.positional_child(0);
        let f = FocusIndex {
            order: vec![parent.clone(), child.clone(), id(2)],
        };
        assert_eq!(f.skip_subtree(&parent), Some(&id(2)));
        assert_eq!(f.skip_subtree(&id(2)), Some(&parent), "quay vòng");
        let lone = focus_of(&[1]);
        assert_eq!(lone.skip_subtree(&id(1)), None);
        assert_eq!(
            f.skip_subtree(&id(7)),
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
        assert_eq!(index.focus.order.len(), 2);
    }

    /// Cây `column[a, m[b, c], d]` (nút 0..=5 theo thứ tự duyệt trước), chỉ mục có phạm vi focus là cây con
    /// của `m` (nút 2, `2..5`): U-OVERLAY chưa điền `focus_scope_root` nên phạm vi được ép ở đây.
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
        assert_eq!(built.focus.order.len(), 4, "không phạm vi: cả bốn nút");
        let scope = built.nodes[2].end;
        assert_eq!(scope, 5, "m chứa b và c");
        let index = InputIndex::with_scope(built.nodes, Some(2..scope));
        (tree, index)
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
        assert_eq!(index.focus.order, [b.clone(), c.clone()]);
        assert_eq!(index.focus.step(None, false), Some(&b));
        assert_eq!(
            index.focus.step(Some(&c), false),
            Some(&b),
            "quay vòng trong modal"
        );
        assert_eq!(index.focus.step(Some(&b), true), Some(&c));
        assert_eq!(
            index.focus.step(Some(&a), false),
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
}
