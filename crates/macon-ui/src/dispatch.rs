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
//!       [`focus_scope_root`]: nút `modal` đứng sau cùng theo thứ tự duyệt trước, xem `crate::widgets::modal`). Dừng
//!       (đích: điều hướng).
//!    5. Hành động mặc định của widget đang focus cho phím điều hướng còn lại: nút: Enter kích hoạt.
//!    6. Esc không ai dùng (widget đang focus không giữ Esc, `Ui::on_key` không nhận) khi có modal: phát `on_dismiss` của
//!       modal trên cùng (nuốt kể cả khi modal không có `on_dismiss` hoặc bị vô hiệu, khi đó không phát gì, như nhấp
//!       lên scrim của modal vô hiệu; đích: modal).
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
//!   `cursor_icon`. Chỉ nút bấm và widget focus được là widget **tương tác** (đếm nhấp, `interactive_ids`,
//!   kiểm vùng bấm): nhãn chỉ có `cursor_icon` nhận hover, nhấn và hình con trỏ nhưng không đếm nhấp (nhấn
//!   vào nó cắt chuỗi nhấp) và không có trong `interactive_ids`. Nút vô hiệu vẫn chặn phần bên dưới nhưng
//!   không hover, không nhấn, không focus. Khi có phạm vi modal, chỉ nút trong phạm vi được xét, phần còn lại bị chặn; nhấn rồi nhả lên chính nút `modal`
//!   (scrim) phát `on_dismiss`, còn chỗ trống của nội dung modal không phải đích nào (`InputNode::block`).
//! - Hover vào/ra cập nhật `UiRuntime::hovered`; `set_cursor` chỉ gọi khi hình đổi. Khi hover không đổi
//!   thì không cấp phát. Đang capture (kéo), hover vẫn đi theo widget dưới con trỏ (nút đang kéo hiện nhấn
//!   khi con trỏ ở trong nó, nhả khi ra ngoài); hình con trỏ theo chủ capture.
//! - Nhấn nút chính: nếu đích focus được thì nhận focus (đích không focus được, hoặc nhấn vào chỗ trống, thì
//!   không đổi focus), rồi `PointerCapture::begin`. Nhả trên đúng widget đó mà vẫn nằm trong nó là click.
//! - `click_count` dùng **hẹn giờ 500 ms** của UI (`Context` không có `now()`; hẹn nội bộ không tới app): nhấn
//!   lần nữa trên cùng widget khi hẹn còn thì đếm tiếp, quá hạn hoặc đổi widget thì về 1.
//! - Capture và dựng lại khung: khi chốt khung mà chủ capture bị vô hiệu, có vùng rỗng hoặc không còn
//!   trong chỉ mục thì capture bị huỷ và trạng thái nhấn của nó bị xoá (không thì nút bị vô hiệu hay cuộn khỏi
//!   vùng nhìn rồi bật lại/hiện lại cùng id vẫn phát thông điệp khi nhả nút chuột đã nhấn từ trước).
//! - Mất focus cửa sổ: huỷ capture, bỏ trạng thái nhấn và chuỗi nhấp. `PointerLeft` không huỷ capture; huỷ
//!   khi có lần nhấn mới mà capture còn (xem [`crate::capture`]).
//! - Nút phụ (giữa, phải...), cuộn và `ModifiersChanged` chưa widget nào xử lý nên chuyển tiếp cho app, trừ nút
//!   giữa và cuộn trên thanh tab (mục dưới).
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
//!   hiệu, có vùng rỗng hay ra ngoài phạm vi modal, nút chính mất capture ([`frame_committed`]); mất focus cửa sổ
//!   ([`window_focus_lost`]); nhấn nút khác. Lần nhả của lần nhấn đã huỷ không kích hoạt và không tới app (bảng ở
//!   `changes/U-TABS.md`; phạm vi modal: bảng "Đường giao sự kiện × trạng thái modal" ở `changes/U-OVERLAY.md`).
//! - Cuộn: con lăn trên thanh tràn cuộn dải tab (`TabBar::wheel`, hình học của khung đã vẽ, độ lệch của state) và không
//!   tới app; thanh không cuộn được (không tràn, hay đã ở đầu mút theo hướng đó) thì sự kiện đi tiếp cho app. Như mọi
//!   đường con trỏ của thanh, đích lấy từ `InputIndex::hit` (giới hạn theo phạm vi modal): thanh nằm dưới modal không
//!   cuộn, không hover, không nhận nút giữa.
//! - Bàn phím (thanh đang focus): ←/→, Home/End, Enter (phím điều hướng: bước 1.5) và Space, Delete (bước 1.3) theo
//!   `TabBar::key`; phím khác bị thanh nuốt như với nút. Lần lặp của phím đã được thanh xử lý bị nuốt (không chọn
//!   tiếp khi giữ phím mũi tên). Phím không phụ thuộc hình học hay hover: `TabBar` của chỉ mục là cây của chính khung đã
//!   vẽ (chỉ mục và khung được thay trong cùng một `RedrawRequested`).
//! - Tab chọn nằm trong dải đã vẽ: khi dựng khung, [`settle_tabs`] đưa tab chọn vào dải (`TabStrip::reveal`) trừ khi
//!   độ lệch hiện tại là lựa chọn của người dùng (chi tiết ở hàm).
//!
//! # Widget có vùng rỗng
//!
//! Widget có **vùng thấy được rỗng** là widget mà `rect` giao `clip` giao **viewport** (rect của gốc, tức cửa sổ)
//! rộng hoặc cao bằng 0 (hoặc không hữu hạn): hoặc `rect` đã có một chiều bằng 0 (kể cả viewport 0), hoặc `rect`
//! bị cắt hoàn toàn (ví dụ nút cuộn khỏi vùng nhìn của `ScrollView`), hoặc `rect` nằm hoàn toàn ngoài cửa sổ (cột
//! tràn khỏi cửa sổ, nội dung modal cao hơn cửa sổ). Một quy tắc cho mọi widget, trong modal hay không (review
//! overlay-r3). Vùng rỗng không có chỗ để
//! trỏ vào, nên mọi trường hợp cùng một chính sách: không bấm được (hit-test; `Rect::contains` đã loại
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
use crate::engine::geometry::{Point, Rect};
use crate::engine::input::{
    ButtonState, CursorIcon, Key, Modifiers, NamedKey, PhysicalKey, PointerButton, ScrollDelta,
};
use crate::engine::platform::PlatformEvent;
use crate::engine::scheduler::TimerId;
use crate::id::{Key as WidgetKey, Segment, WidgetId};
use crate::keyboard::{KeyDest, Keyboard};
use crate::layouts::{LayoutTree, intersect};
use crate::runtime::{OverlayEntry, UiRuntime, resolve_elements};
use crate::shortcuts::KeyChord;
use crate::themes::Theme;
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
    /// Lớp phủ (`Modal`): nhấp lên scrim (chính nút `modal`) phát `on_dismiss`; Esc cũng vậy (bước 1.6).
    Modal {
        on_dismiss: Option<Msg>,
        /// Khóa của widget nhận focus khi modal mở.
        initial_focus: Option<WidgetKey>,
    },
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
        ElementKind::Modal {
            on_dismiss,
            initial_focus,
            ..
        } => Behavior::Modal {
            on_dismiss: on_dismiss.clone(),
            initial_focus: initial_focus.clone(),
        },
        ElementKind::TabBar(bar) => Behavior::TabBar(Box::new(bar.clone())),
        ElementKind::Label { .. }
        | ElementKind::Panel
        | ElementKind::Row
        | ElementKind::Column
        | ElementKind::Stack
        | ElementKind::ScrollView => Behavior::Inert,
    }
}

/// Một nút của chỉ mục: bản chụp những gì input cần, cùng thứ tự duyệt trước với cây.
#[derive(Debug, Clone)]
pub(crate) struct InputNode<Msg> {
    pub id: WidgetId,
    /// Chỉ số của cha trong chỉ mục.
    pub parent: Option<usize>,
    /// Chỉ số ngay sau hậu duệ cuối: cây con của nút này là `[chỉ số, end)`.
    pub end: usize,
    depth: usize,
    rect: Rect,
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
    /// Nhận click hoặc focus (nút bấm, hoặc widget focus được): tham gia đếm nhấp, `interactive_ids` và
    /// kiểm vùng bấm. Chỉ có `cursor_icon` thì là `target` nhưng không `interactive`.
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

/// Chỉ số các nút `modal` theo thứ tự duyệt trước: lớp dưới trước, lớp trên sau (thứ tự vẽ).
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
    /// Dựng chỉ mục từ cây và layout của cùng một khung. Cây trùng khóa (đã bị `reconcile` chặn từ trước) cho
    /// chỉ mục rỗng.
    pub fn build(tree: &Element<Msg>, layout: &LayoutTree) -> Self {
        let Ok(resolved) = resolve_elements(tree) else {
            return Self::default();
        };
        let mut nodes: Vec<InputNode<Msg>> = Vec::with_capacity(resolved.len());
        let viewport = layout.nodes().first().map(|root| root.rect);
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
                        // Vùng nhìn của MỌI widget bị cắt theo viewport (rect của gốc): widget nằm hoàn toàn ngoài
                        // cửa sổ có vùng rỗng, trong modal hay không (mục "Widget có vùng rỗng" ở `//!`).
                        let clip = match viewport {
                            Some(view) => Some(node.clip.map_or(view, |c| intersect(c, view))),
                            None => node.clip,
                        };
                        let visible = clip.map_or(node.rect, |c| intersect(c, node.rect)).size;
                        // `!(rộng > 0 && cao > 0)` chứ không phải `rộng <= 0 || cao <= 0`: NaN cũng là rỗng.
                        // Không xét `clip`: `rect` kích thước 0 mà không bị cắt cũng là vùng rỗng.
                        let empty = !(visible.width > 0.0 && visible.height > 0.0);
                        (node.rect, clip, empty)
                    });
            let behavior = behavior_of(element.kind());
            let focusable = element.is_focusable() && !empty;
            let props = element.interaction_props();
            let is_modal = matches!(behavior, Behavior::Modal { .. });
            let block = parent.is_some_and(|p| matches!(nodes[p].behavior, Behavior::Modal { .. }));
            let clickable = matches!(behavior, Behavior::Button { .. } | Behavior::TabBar(_));
            let interactive = clickable || focusable;
            let default_cursor = if clickable {
                CursorIcon::Pointer
            } else {
                CursorIcon::Default
            };
            nodes.push(InputNode {
                id,
                parent,
                end: 0,
                depth,
                rect,
                clip,
                behavior,
                block,
                disabled: element.is_disabled(),
                focusable,
                capture: props.key_capture,
                cursor: props.cursor.unwrap_or(default_cursor),
                // Nút `modal` là đích của con trỏ (scrim): nhận hover, nhấn, nhấp để phát `on_dismiss`.
                target: interactive || props.cursor.is_some() || is_modal,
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

/// Thứ tự focus: widget focus được (duyệt trước) trong phạm vi `scope` (`None`: cả cây). `build` truyền cây con
/// của [`focus_scope_root`] (nút `modal` đứng sau cùng theo thứ tự cây, `None` khi không có modal); là hàm thuần nên
/// test cũng truyền được phạm vi tuỳ ý qua [`InputIndex::with_scope`].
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

    /// Vùng mà hit-test ([`InputIndex::hit`]) coi là của widget `id`: `rect` giao `clip` (`clip` đã giao viewport).
    /// `None` nếu `id` không có trong chỉ mục. Không xét phạm vi modal hay widget khác che lên.
    pub fn hit_region(&self, id: &WidgetId) -> Option<Rect> {
        self.node(id)
            .map(|node| node.clip.map_or(node.rect, |c| intersect(c, node.rect)))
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

#[derive(Debug, Clone)]
struct ClickTrack {
    target: WidgetId,
    count: u32,
    timer: TimerId,
}

/// Trạng thái input không thuộc runtime: vị trí con trỏ, hình con trỏ đã đặt, chuỗi nhấp, hợp phím thoát, và
/// máy trạng thái bàn phím.
#[derive(Debug, Clone)]
pub(crate) struct InputState {
    pointer: Option<Point>,
    cursor: CursorIcon,
    click: Option<ClickTrack>,
    click_count: u32,
    pub focus_escape: Option<KeyChord>,
    /// Đích của phím đang giữ, chữ chờ và focus đang chờ (xem `crate::keyboard`).
    pub keyboard: Keyboard,
    /// Lần nhấn nút chính và nút giữa đang giữ trên thanh tab (máy trạng thái ở [`TabPresses`]).
    presses: TabPresses,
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
            click: None,
            click_count: 0,
            focus_escape: KeyChord::parse(DEFAULT_FOCUS_ESCAPE).ok(),
            keyboard: Keyboard::default(),
            presses: TabPresses::default(),
        }
    }
}

impl InputState {
    /// Số lần nhấp liên tiếp của lần nhấn gần nhất (0 nếu chưa nhấn lần nào).
    pub fn click_count(&self) -> u32 {
        self.click_count
    }

    /// Quên chuỗi nhấp mà không huỷ hẹn giờ của nó (hẹn giờ đã thuộc về một engine không còn). `click_count` giữ
    /// giá trị của lần nhấn gần nhất.
    pub fn forget_click_chain(&mut self) {
        self.click = None;
    }

    /// Hẹn giờ nhấp đúp đã hết hạn: quên chuỗi nhấp (`click_count` giữ giá trị của lần nhấn gần nhất).
    pub fn click_timer_fired(&mut self, id: TimerId) {
        if self.click.as_ref().is_some_and(|t| t.timer == id) {
            self.click = None;
        }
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

/// Kết quả một bước: thông điệp widget phát ra và có chuyển tiếp sự kiện gốc cho app không.
#[derive(Debug)]
pub(crate) struct Routed<Msg> {
    pub messages: Vec<Msg>,
    pub forward: bool,
    /// Widget mà sự kiện chuyển tiếp được gửi tới (phím, văn bản, IME); `UiCx::event_target`.
    pub target: Option<WidgetId>,
}

impl<Msg> Routed<Msg> {
    fn consumed() -> Self {
        Self {
            messages: Vec::new(),
            forward: false,
            target: None,
        }
    }

    /// Chuyển tiếp cho app, không gắn với widget nào (con trỏ, nút phụ, cuộn...).
    fn forward() -> Self {
        Self {
            messages: Vec::new(),
            forward: true,
            target: None,
        }
    }

    /// Chuyển tiếp cho app như một sự kiện gửi tới widget `target`.
    fn forward_to(target: WidgetId) -> Self {
        Self {
            messages: Vec::new(),
            forward: true,
            target: Some(target),
        }
    }

    fn messages(messages: Vec<Msg>) -> Self {
        Self {
            messages,
            forward: false,
            target: None,
        }
    }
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
pub(crate) fn settle_overlays<Msg>(
    index: &InputIndex<Msg>,
    runtime: &mut UiRuntime,
    gone: &[WidgetId],
) {
    let old = std::mem::take(runtime.overlays_mut());
    let focus = runtime.focused().cloned();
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
        runtime.set_focus(target);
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

/// `PointerMoved`.
pub(crate) fn pointer_moved<Msg: Clone>(env: &mut Env<'_, Msg>, position: Point) -> Routed<Msg> {
    env.input.pointer = Some(position);
    sync_and_redraw(env);
    Routed::consumed()
}

/// `PointerLeft`: bỏ hover; capture giữ nguyên.
pub(crate) fn pointer_left<Msg: Clone>(env: &mut Env<'_, Msg>) -> Routed<Msg> {
    env.input.pointer = None;
    sync_and_redraw(env);
    Routed::consumed()
}

/// `PointerButton`: nút chính được xử lý ở đây, nút giữa ở [`middle_button`]; nút khác chuyển tiếp cho app (lần
/// nhấn của chúng là "nhấn nút khác": huỷ lần nhấn đang giữ trên thanh tab).
pub(crate) fn pointer_button<Msg: Clone>(
    env: &mut Env<'_, Msg>,
    button: PointerButton,
    state: ButtonState,
    position: Point,
) -> Routed<Msg> {
    if button == PointerButton::Middle {
        return middle_button(env, state, position);
    }
    if button != PointerButton::Primary {
        if state == ButtonState::Pressed {
            env.input.presses.cancel_all();
        }
        return Routed::forward();
    }
    env.input.pointer = Some(position);
    match state {
        ButtonState::Pressed => press(env, position),
        ButtonState::Released => release(env, position),
    }
}

fn cancel_ui_timer<Msg>(env: &mut Env<'_, Msg>, timer: TimerId) {
    if env.ui_timers.remove(&timer) {
        env.host.cancel_timer(timer);
    }
}

fn drop_click<Msg>(env: &mut Env<'_, Msg>) {
    if let Some(track) = env.input.click.take() {
        cancel_ui_timer(env, track.timer);
    }
}

/// Ghi một lần nhấn trên `target`: đếm tiếp nếu cùng widget và hẹn còn, không thì về 1; hẹn lại 500 ms.
fn register_click<Msg>(env: &mut Env<'_, Msg>, target: &WidgetId) {
    let previous = env.input.click.take();
    let count = match &previous {
        Some(track) if track.target == *target => track.count.saturating_add(1),
        _ => 1,
    };
    if let Some(track) = previous {
        cancel_ui_timer(env, track.timer);
    }
    env.input.click_count = count;
    // Hết ngân sách hẹn giờ thì thôi: lần nhấn kế tiếp tính lại từ 1.
    if let Ok(timer) = env.host.set_timer_after(DOUBLE_CLICK) {
        env.ui_timers.insert(timer);
        env.input.click = Some(ClickTrack {
            target: target.clone(),
            count,
            timer,
        });
    }
}

fn press<Msg: Clone>(env: &mut Env<'_, Msg>, position: Point) -> Routed<Msg> {
    let index = env.index;
    let mut changed = false;
    // Lần nhả trước bị mất (nhả ngoài cửa sổ): bỏ capture cũ trước khi bắt đầu cái mới.
    if let Some(stale) = env.runtime.capture_mut().press_while_captured() {
        changed |= set_pressed(env.runtime, &stale, false);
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
        Behavior::Inert | Behavior::Button { .. } | Behavior::Modal { .. } => None,
    });
    env.input.presses.cancel(TabButton::Middle);
    env.input.presses.press(TabButton::Primary, armed);
    match hit {
        None => drop_click(env),
        Some(node) => {
            // Chỉ widget nhận click hoặc focus mới đếm nhấp; đích chỉ có `cursor_icon` thì cắt chuỗi nhấp.
            if node.interactive {
                register_click(env, &node.id);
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
    Routed::consumed()
}

fn release<Msg: Clone>(env: &mut Env<'_, Msg>, position: Point) -> Routed<Msg> {
    let index = env.index;
    let tab_press = env.input.presses.release(TabButton::Primary);
    let Some(owner) = env.runtime.capture().owner().cloned() else {
        sync_and_redraw(env);
        return Routed::consumed();
    };
    env.runtime.capture_mut().release(&owner);
    set_pressed(env.runtime, &owner, false);
    // Click: nhả trên đúng chủ capture và vẫn ở trong nó.
    let clicked = index
        .hit(position)
        .filter(|node| !node.disabled && node.id == owner);
    let messages = match clicked {
        None => Vec::new(),
        Some(node) => match &node.behavior {
            Behavior::TabBar(bar) => tab_click(env, node, bar, position, tab_press),
            Behavior::Inert | Behavior::Button { .. } | Behavior::Modal { .. } => {
                activation_messages(node)
            }
        },
    };
    // Luôn vẽ lại: trạng thái nhấn vừa đổi (và độ lệch cuộn nếu vừa bấm nút cuộn của thanh tab).
    sync_pointer(index, env.runtime, env.input, env.host, env.frames, true);
    env.host.request_redraw();
    Routed::messages(messages)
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
            Behavior::Inert | Behavior::Button { .. } | Behavior::Modal { .. } => None,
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

/// `Scroll` (con lăn, bàn di): thanh tab dưới con trỏ cuộn dải tab nếu cuộn được theo hướng đó; không thì
/// chuyển tiếp cho app (widget khác chưa xử lý cuộn: U7). Hình học lấy từ khung đã vẽ, độ lệch từ state (các bước cuộn
/// liên tiếp trước khung kế tiếp cộng dồn).
pub(crate) fn scroll<Msg: Clone>(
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

/// Thông điệp phát ra khi kích hoạt widget (nhấp, phím, Esc của modal). Nguồn duy nhất của luật vô hiệu cho mọi
/// đường: widget vô hiệu không phát gì (nhưng vẫn chặn và vẫn nuốt phím, theo từng đường).
fn activation_messages<Msg: Clone>(node: &InputNode<Msg>) -> Vec<Msg> {
    if node.disabled {
        return Vec::new();
    }
    match &node.behavior {
        Behavior::Button { on_press } => on_press.iter().cloned().collect(),
        Behavior::Modal { on_dismiss, .. } => on_dismiss.iter().cloned().collect(),
        // Nhấp vào thanh tab phụ thuộc vị trí (`tab_click`); phím đi qua `key_action`.
        Behavior::TabBar(_) | Behavior::Inert => Vec::new(),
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
    // Chủ capture nằm ngoài phạm vi modal (modal vừa mở lúc đang nhấn) cũng bị huỷ: phần bên dưới không nhận nhả.
    if index
        .node(&owner)
        .is_none_or(|node| node.disabled || node.empty)
        || !index.in_scope(&owner)
    {
        runtime.capture_mut().release(&owner);
        set_pressed(runtime, &owner, false);
    }
}

/// Sau mỗi lần vẽ (một khung mới được chốt, `frames` là khung vừa vẽ, `gone` là các widget bị gỡ hoặc reset ở lần dựng
/// của khung này, rỗng nếu không dựng lại): lần nhấn đang giữ trên một thanh tab bị **huỷ** ([`TabPresses::cancel`])
/// nếu thanh bị gỡ, bị reset, bị vô hiệu, có vùng rỗng hay ra ngoài phạm vi focus (modal mở phía trên nó), nếu khung
/// mới không còn vùng của đích (cùng loại, cùng khoá:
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
                // Modal mở phía trên thanh: bẫy focus cắt lần nhấn, kể cả khi modal đóng trước lúc nhả.
                && index.in_scope(bar)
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
        // Esc của modal là bước 1.6 (sau widget đang focus), không phải hành động riêng của nút `modal`.
        Behavior::Modal { .. } | Behavior::Inert => false,
    }
}

/// Widget có chuyển tiếp cho app phím/chữ/IME mà nó không tự xử lý không? Chỉ widget "app đóng vai" (không có
/// hành vi riêng, nhưng focus được) mới chuyển tiếp. Widget có hành vi riêng (nút) nuốt: nếu không thì
/// Space kích hoạt nút sẽ để lại `TextInput(" ")` tới app, và chữ gõ khi nút đang focus sẽ tới app mà app
/// không biết đích. Không có nhánh `_`: widget mới phải chọn.
fn forwards_unhandled<Msg>(node: &InputNode<Msg>) -> bool {
    match &node.behavior {
        Behavior::Inert => true,
        // Nút `modal` không focus được nên không bao giờ là đích của phím; chọn `false` cho đủ nhánh.
        Behavior::Button { .. } | Behavior::Modal { .. } | Behavior::TabBar(_) => false,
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
        Behavior::Button { .. } | Behavior::Modal { .. } | Behavior::Inert => {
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
            None if forwards_unhandled(node) => {
                (KeyDest::Forward(id.clone()), Routed::forward_to(id))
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
/// `changes/U-OVERLAY.md`): đích chuyển tiếp `target` của một phím đang giữ còn nhận được lần lặp, chữ đi kèm và lần
/// nhả khi và chỉ khi nó có trong chỉ mục của khung đã chốt và nằm trong phạm vi focus hiện tại (cây con của modal
/// trên cùng, cả cây nếu không có modal). Dùng ở hai chỗ: khi chốt khung (`Keyboard::frame_committed`, quên vĩnh viễn)
/// và lúc giao ([`route_key_repeat`], [`key_released`], [`text_input`]).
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
/// trong phạm vi focus, điều hướng lại (trong phạm vi hiện tại) nếu lần nhấn đã điều hướng, còn lại nuốt (không kích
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
        KeyDest::Widget(_) | KeyDest::App | KeyDest::Nobody => Routed::consumed(),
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
/// vai" chuyển tiếp cho app.
pub(crate) fn ime_to_focused<Msg>(env: &mut Env<'_, Msg>) -> Routed<Msg> {
    match focused_node(env.index, env.runtime) {
        Some(node) if forwards_unhandled(node) => Routed::forward_to(node.id.clone()),
        _ => Routed::consumed(),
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
            parent,
            end,
            depth: usize::from(parent.is_some()),
            rect: Rect::new(Point::new(0.0, 0.0), Size::new(10.0, 10.0)),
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
        let index = InputIndex::build(&tree, &layout);
        let parents: Vec<_> = index.nodes.iter().map(|n| n.parent).collect();
        assert_eq!(parents, [None, Some(0), Some(1), Some(1), Some(0)]);
        let ends: Vec<_> = index.nodes.iter().map(|n| n.end).collect();
        assert_eq!(ends, [5, 4, 3, 4, 5]);
        // Mọi nút cùng một rect: nút sau trong duyệt trước nằm trên, là nút "c".
        assert_eq!(index.hit(Point::new(1.0, 1.0)).map(|n| &n.id), Some(&id(1)));
        assert_eq!(index.focus.order.len(), 2);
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
        let built = InputIndex::build(&tree, &layout);
        assert_eq!(built.nodes.len(), 6);
        assert_eq!(built.focus.order.len(), 4, "không phạm vi: cả bốn nút");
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
