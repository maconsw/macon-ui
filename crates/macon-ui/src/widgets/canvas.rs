//! `Canvas`: widget để app tự vẽ (chỗ cắm của `term_view` ở macon-term).
//!
//! App đưa vào một **painter** `Fn(&CanvasPaint) -> DisplayList` và (tuỳ chọn) một bộ nhận sự kiện
//! `Fn(CanvasEvent) -> Option<Msg>`. Canvas không có nền, viền hay chữ của riêng nó: mọi thứ nhìn thấy do
//! painter phát ra. Layout mặc định là `Fill × Fill`.
//!
//! # Hợp đồng của painter (ADR 0017 QĐ-6.1, điều khoản H2)
//!
//! **Painter KHÔNG được gọi mỗi khung** (với `runtime` đã `reconcile` cây có canvas: `UiApp` luôn làm vậy; gọi
//! [`paint`](crate::paint::paint) trên runtime chưa reconcile là lỗi `PaintError::NotReconciled`, painter không
//! chạy). Kết quả của lần gọi gần nhất được giữ (theo `WidgetId`) và dùng lại
//! nguyên cho tới khi **ít nhất một** hàng của bảng dưới đây đúng (so với lần painter chạy gần nhất của cùng
//! widget):
//!
//! | # | Điều kiện | Cài đặt ở đây |
//! |---|---|---|
//! | K1 | canvas mới xuất hiện, hoặc bị reset (đổi loại tại cùng id, hoặc có tổ tiên đổi loại) | bộ nhớ đệm khoá theo **đời** (id và thế hệ do `reconcile` cấp mới khi widget xuất hiện hoặc bị đặt lại): `reconcile` kết thúc đời của id bị gỡ hoặc đặt lại (`CanvasLife::retire`), đời mới không đọc được mục của đời cũ; `paint` bỏ mục của id không còn là canvas |
//! | K2 | [`Canvas::paint_key`] khác | khoá bộ nhớ đệm |
//! | K3 | `rect` của canvas khác (tuyệt đối, đã snap) | khoá bộ nhớ đệm |
//! | K4 | `scale_factor` khác | khoá bộ nhớ đệm |
//! | K5 | theme khác | khoá bộ nhớ đệm |
//! | K6 | thế hệ chữ khác (`Context::text_generation` của engine, qua [`PaintInput::text_generation`](crate::paint::PaintInput::text_generation)) | khoá bộ nhớ đệm (`changes/U-TEXTGEN.md`) |
//! | K7 | `focused`, `hovered` hoặc `pressed` của canvas đổi | khoá bộ nhớ đệm |
//! | K8 | đường toàn bộ chạy (oracle, test) | bộ nhớ đệm chỉ là tối ưu: kết quả phải bằng nhau |
//!
//! Cùng khoá còn có `window_focused`: painter nhận trường đó ([`CanvasPaint::window_focused`]) nên đổi nó
//! cũng phải chạy lại painter. Bảng K1–K8 của ADR chưa liệt kê hàng này (xem `changes/U-CANVAS.md`).
//!
//! **Không** làm painter chạy lại: một `Callback`/painter mới (mỗi `view` đều tạo closure mới), `request_redraw`,
//! `UiCx::invalidate`, thời gian trôi, dữ liệu chia sẻ (`Arc<Mutex<..>>`) đổi. Cách **duy nhất** để app ép
//! painter chạy lại là đổi [`Canvas::paint_key`]. Painter khác mà `paint_key` giữ nguyên là lỗi của app.
//!
//! Hệ quả: painter là hàm thuần (H8). Nó chỉ được đọc thứ đã bắt khi `view` dựng canvas, không I/O, không đọc
//! đồng hồ hay dữ liệu chia sẻ. App đọc thời gian trong painter (ví dụ nhấp nháy con trỏ) sẽ thấy canvas "đứng
//! hình".
//!
//! ## Mẫu nhấp nháy con trỏ terminal
//!
//! 1. App giữ `cursor_on: bool` và `grid_generation: u64` trong trạng thái.
//! 2. Hẹn giờ bằng `cx.set_timer_after(BLINK)`; ở `on_platform_event(Timer(id))` lật `cursor_on`, gọi
//!    `cx.request_redraw()` và hẹn lại.
//! 3. `view` phát `Canvas::new(painter).paint_key(hash(grid_generation, cursor_on))`; painter đọc `cursor_on`
//!    từ giá trị đã bắt (bản sao trong closure), không đọc đồng hồ.
//!
//! # Vẽ
//!
//! Painter nhận `rect` **tuyệt đối** (đã snap vào pixel vật lý), nên không phải dịch lại hàng nghìn
//! primitive. Kết quả được **chuyển** (không clone) vào một `ClipGroup` cắt theo `rect` giao với vùng clip
//! của tổ tiên. Rect rỗng, hoặc bị clip hết, thì painter không được gọi. Bản sao duy nhất là bản giữ trong bộ
//! nhớ đệm (một lần mỗi khi painter chạy); khung dùng lại bộ nhớ đệm clone bản đó vào danh sách đầu ra cho
//! tới khi `Arc<DisplayList>` (U-P1) cho phép dùng chung.
//!
//! # Sự kiện
//!
//! Toạ độ của [`CanvasEvent`] là **cục bộ** (gốc ở góc trên-trái của canvas). Sự kiện tới bộ nhận
//! [`Canvas::on_event`], **không** tới `Ui::on_platform_event`. `dispatch` (U6) chọn đích theo các quy tắc chung
//! của nó (thứ tự đầy đủ ở `//!` của `dispatch`, mục "Canvas"):
//!
//! - **Con trỏ.** Canvas có bộ nhận (hoặc có [`Canvas::cursor`] khác mặc định) là đích của con trỏ: nhận hover,
//!   hình con trỏ, `PointerMoved` và nút chính (nhấn thì nhận focus nếu focus được, rồi giữ pointer capture: kéo
//!   ra ngoài canvas vẫn nhận `PointerMoved` và lần nhả, toạ độ cục bộ âm hoặc lớn hơn cỡ). `PointerLeft` khi
//!   hover rời canvas. Nút phụ và `Scroll` tới canvas có bộ nhận dưới con trỏ (hoặc đang giữ capture); không có
//!   thì chúng vẫn chuyển tiếp cho app như trước. Canvas có bộ nhận là widget **tương tác** (đếm nhấp, có trong
//!   `UiApp::interactive_ids` nên được `audit_targets` kiểm vùng bấm), kể cả khi `focusable(false)`; canvas chỉ có
//!   `cursor` thì không.
//! - **Bàn phím.** Lần nhấn, văn bản độc lập (dán, IME chốt chữ) và `Ime*` chỉ tới canvas **đang có focus** và đã
//!   nhận `FocusGained` (không bao giờ trước nó);
//!   lần lặp, lần nhả và chữ đi kèm một lần nhấn đi theo đích của lần nhấn đó (quy tắc phím vật lý của U6).
//!   Phím điều hướng (Tab, Escape, mũi tên, Enter, PageUp/Down, Home/End) chỉ tới canvas khi nó giữ nhóm đó
//!   ([`Canvas::key_capture`]; terminal: `KeyCapture::ALL`). Phím tắt cấp app (`Ui::on_key`) và hợp phím thoát
//!   focus vẫn chạy trước.
//! - **Thứ tự gọi bộ nhận.** Mọi lần gọi bộ nhận đi qua một cổng: bộ nhận được gọi cho **một** sự kiện, rồi
//!   `Ui::on_message` của thông điệp nó trả chạy ngay, trước khi bộ nhận (của canvas này hay canvas khác) được gọi lần
//!   nữa. Bộ nhận đọc trạng thái chia sẻ với app (`Arc<Mutex<..>>`) vì vậy luôn thấy phản ứng của app với mọi sự kiện
//!   canvas đã nhận trước đó.
//! - **Chuyển trạng thái** (`FocusGained`, `FocusLost`, `PointerLeft`, `CaptureLost`) được phát đúng một lần mỗi
//!   lần đổi, dù đổi ở đâu (nhấp, Tab, `UiCx::focus`, chốt khung), và **ngay** trong sự kiện gây ra nó, kể cả khi
//!   `on_message` đổi focus (đồng bộ sau mỗi `on_message`, trước thông điệp kế và trước khi bộ nhận được gọi cho sự kiện
//!   hiện tại: lần nhấn chuột focus canvas A mà `on_message` của `FocusGained` chuyển focus sang B thì A nhận
//!   `FocusGained`, `FocusLost`, B nhận `FocusGained`, **rồi** A mới nhận lần nhấn). Canvas bị gỡ khỏi cây, hoặc bị đặt lại (đổi loại,
//!   hoặc có tổ tiên đổi loại, kể cả khi khung mới có canvas cùng id) khi đang focus, hover hoặc giữ capture nhận
//!   `CaptureLost`/`PointerLeft`/`FocusLost` qua bộ nhận **của chính nó** (khung trước); canvas mới cùng id bắt đầu
//!   như canvas mới (không kế thừa focus, capture, chuỗi nhấp, cỡ đã báo hay lệnh vẽ). `CaptureLost` là mất capture
//!   không do người dùng nhả: mất focus cửa sổ, canvas bị gỡ hoặc đặt lại, vô hiệu hoặc bị cắt hoàn toàn, lần nhấn mới
//!   khi lần nhả trước bị mất.
//! - **`WindowFocus`** tới canvas đang có focus khi cửa sổ đổi focus (sau `CaptureLost` nếu cùng lúc mất capture).
//! - **`Resized`** sau mỗi lần dựng khung (báo **sau** khi khung đó đã được vẽ, trước khung kế) mà cỡ do layout cấp
//!   (hoặc `scale_factor`) khác lần đã báo, kể cả lần
//!   đầu và kể cả khi canvas vừa bị đặt lại (đổi loại, hoặc có tổ tiên đổi loại: canvas coi như mới). `scale_factor`
//!   không hữu hạn hoặc không dương từ host bị `UiApp` bỏ (giữ tỉ lệ cũ) nên không bao giờ tới đây.
//! - **Gắn bộ nhận giữa chừng.** Chỉ điều đã tới bộ nhận mới được coi là "đã báo". Canvas `focusable(true)` chưa có
//!   [`Canvas::on_event`] mà nhận focus hay được cấp cỡ thì không ai nghe và không gì được ghi; khung đầu tiên app gắn
//!   bộ nhận (cùng canvas, không đặt lại) báo trạng thái hiện tại: `Resized` của cỡ lúc đó và `FocusGained` nếu
//!   đang focus, trước mọi phím. Gỡ bộ nhận rồi gắn lại thì chỉ báo điều đã đổi trong lúc gỡ (cỡ khác, focus có lại);
//!   thông báo mất trạng thái xảy ra lúc không có bộ nhận thì không ai nhận.
//! - **IME.** Khi canvas có focus và có [`Canvas::ime_cursor_area`], UI đổi vùng sang toạ độ tuyệt đối và báo
//!   cho host khi vùng **của canvas** đổi (hoặc canvas vừa nhận focus), và chỉ nếu nó khác vùng **cuối cùng thực
//!   sự gửi cho host**. Vùng cuối cùng đó là một trạng thái chung với `UiCx::set_ime_cursor_area`: app báo A, canvas
//!   báo B, app báo lại A thì host nhận A (canvas không giành lại B cho tới khi vùng của nó đổi hoặc nó nhận focus
//!   lại); mất rồi có lại focus mà host vẫn giữ đúng vùng của canvas thì không báo lại. Canvas đang focus mà bỏ
//!   `ime_cursor_area` (dù một khung) thì vùng của nó bị quên: khai báo lại cùng vùng sau khi app đã đặt vùng khác vẫn
//!   tới host.

use crate::callback::Callback;
use crate::components::{Element, ElementKind, KeyCapture};
use crate::engine::display_list::{ClipGroup, ClipShape, DisplayList};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{ButtonState, CursorIcon, Key, Modifiers, PointerButton, ScrollDelta};
use crate::engine::platform::PlatformEvent;
use crate::engine::scheduler::TimerId;
use crate::id::WidgetId;
use crate::painter::{NodeCtx, PaintEnv, PaintError, Painter};
use crate::runtime::UiRuntime;
use crate::themes::Theme;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Experimental: Đầu vào của painter. Chỉ đọc; xem hợp đồng "painter không được gọi mỗi khung" ở tài liệu
/// module.
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct CanvasPaint<'a> {
    /// Hình chữ nhật của canvas, toạ độ dp **tuyệt đối** trong cửa sổ, đã snap vào pixel vật lý. Painter
    /// phát primitive trực tiếp theo toạ độ này.
    pub rect: Rect,
    /// Pixel vật lý trên dp.
    pub scale_factor: f32,
    /// Theme hiện tại.
    pub theme: &'a Theme,
    /// Canvas đang giữ focus.
    pub focused: bool,
    /// Con trỏ đang ở trên canvas.
    pub hovered: bool,
    /// Cửa sổ đang có focus.
    pub window_focused: bool,
}

/// Experimental: Sự kiện gửi tới bộ nhận của canvas. Toạ độ là cục bộ (gốc ở góc trên-trái của canvas).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum CanvasEvent {
    /// Con trỏ di chuyển (kể cả khi đang giữ capture và con trỏ đã ra ngoài canvas).
    PointerMoved {
        /// Vị trí cục bộ.
        position: Point,
        /// Phím bổ trợ đang giữ.
        modifiers: Modifiers,
    },
    /// Nhấn hoặc nhả nút chuột.
    PointerButton {
        /// Nút.
        button: PointerButton,
        /// Nhấn hay nhả.
        state: ButtonState,
        /// Vị trí cục bộ.
        position: Point,
        /// Số lần nhấn liên tiếp (1, 2, 3...).
        click_count: u8,
        /// Phím bổ trợ đang giữ.
        modifiers: Modifiers,
    },
    /// Con trỏ rời canvas.
    PointerLeft,
    /// Canvas mất capture không do người dùng nhả (mất focus cửa sổ, widget bị gỡ, lần nhấn mới khi lần nhả trước
    /// đã mất: phát trước lần nhấn đó, kể cả khi lần nhấn mới bắt lại chính canvas này).
    CaptureLost,
    /// Cuộn.
    Scroll {
        /// Độ cuộn.
        delta: ScrollDelta,
        /// Vị trí cục bộ.
        position: Point,
        /// Phím bổ trợ đang giữ.
        modifiers: Modifiers,
    },
    /// Phím. Lần nhấn chỉ tới canvas đang có focus; lần lặp và lần nhả đi theo đích của lần nhấn tương ứng, kể cả khi
    /// focus đã đổi giữa chừng.
    Key {
        /// Phím logic.
        key: Key,
        /// Nhấn hay nhả.
        state: ButtonState,
        /// Do giữ phím lặp lại.
        repeat: bool,
        /// Phím bổ trợ đang giữ.
        modifiers: Modifiers,
    },
    /// Văn bản đã gõ hoặc IME commit. Văn bản độc lập (dán, IME chốt chữ) chỉ tới canvas đang có focus; chữ đi kèm
    /// một lần nhấn đi theo đích của lần nhấn đó.
    Text(String),
    /// Văn bản IME đang soạn (chỉ khi canvas có focus); `text` rỗng là hết soạn.
    ImePreedit {
        /// Văn bản đang soạn.
        text: String,
        /// Khoảng byte của con trỏ trong `text`.
        cursor: Option<(usize, usize)>,
    },
    /// IME bật (chỉ khi canvas có focus).
    ImeEnabled,
    /// IME tắt (chỉ khi canvas có focus).
    ImeDisabled,
    /// Canvas nhận focus.
    FocusGained,
    /// Canvas mất focus.
    FocusLost,
    /// Cửa sổ nhận hoặc mất focus (chỉ tới canvas đang có focus).
    WindowFocus(bool),
    /// Cỡ do layout cấp cho canvas khác lần trước (phát ở lần đầu thấy canvas và mỗi khi cỡ hoặc
    /// `scale_factor` đổi).
    Resized {
        /// Kích thước mới (dp).
        size: Size,
        /// Pixel vật lý trên dp.
        scale_factor: f32,
    },
}

/// Painter: closure `for<'a> Fn(&CanvasPaint<'a>) -> DisplayList`. `PartialEq` so **địa chỉ** như
/// [`Callback`] (hai closure tạo riêng luôn khác nhau); khác nhau ở đây không kích hoạt vẽ lại (QĐ-6.1).
#[derive(Clone)]
pub(crate) struct PaintFn(Arc<dyn for<'a> Fn(&CanvasPaint<'a>) -> DisplayList + Send + Sync>);

impl PartialEq for PaintFn {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for PaintFn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PaintFn(..)")
    }
}

/// Experimental: Mô tả một canvas (painter, bộ nhận sự kiện, focus, phím giữ, con trỏ, vùng IME). Dựng bằng
/// [`Canvas::new`] rồi đưa vào [`Element::canvas`]. Xem tài liệu module về hợp đồng của painter và đường đi
/// của sự kiện.
///
/// `focusable`, `key_capture` và `cursor` ở đây là mặc định **của canvas**; builder cùng tên ở cấp phần tử
/// ([`Element::focusable`], [`Element::key_capture`], [`Element::cursor_icon`]) vẫn dùng được: `focusable` và
/// `cursor_icon` đặt ở phần tử thì thắng, còn `key_capture` của hai nơi được **hợp** lại.
#[derive(Debug, Clone, PartialEq)]
pub struct Canvas<Msg> {
    pub(crate) painter: PaintFn,
    pub(crate) on_event: Option<Callback<CanvasEvent, Option<Msg>>>,
    /// `None`: theo mặc định (có `on_event` thì nhận focus).
    pub(crate) focusable: Option<bool>,
    /// Nhóm phím điều hướng canvas giữ khi đang focus.
    pub(crate) key_capture: KeyCapture,
    /// Vùng con trỏ nhập (cục bộ) cho cửa sổ gợi ý của IME.
    pub(crate) ime_area: Option<Rect>,
    pub(crate) cursor: CursorIcon,
    pub(crate) paint_key: u64,
}

impl<Msg> Canvas<Msg> {
    /// Experimental: Canvas với `painter`. Painter phải là hàm thuần (H8) và **không** được gọi mỗi khung: xem
    /// tài liệu module.
    pub fn new(painter: impl Fn(&CanvasPaint<'_>) -> DisplayList + Send + Sync + 'static) -> Self {
        Self {
            painter: PaintFn(Arc::new(painter)),
            on_event: None,
            focusable: None,
            key_capture: KeyCapture::NONE,
            ime_area: None,
            cursor: CursorIcon::Default,
            paint_key: 0,
        }
    }

    /// Experimental: Bộ nhận sự kiện; trả `Some(msg)` để phát thông điệp tới `Ui::on_message`. Có bộ nhận thì
    /// canvas nhận focus theo mặc định (xem [`Canvas::focusable`]).
    #[must_use]
    pub fn on_event(
        mut self,
        f: impl Fn(CanvasEvent) -> Option<Msg> + Send + Sync + 'static,
    ) -> Self {
        self.on_event = Some(Callback::new(f));
        self
    }

    /// Experimental: Cho phép hay không canvas nhận focus (Tab, bấm chuột). Mặc định `true` khi có
    /// [`Canvas::on_event`], ngược lại `false`.
    #[must_use]
    pub fn focusable(mut self, yes: bool) -> Self {
        self.focusable = Some(yes);
        self
    }

    /// Experimental: Nhóm phím điều hướng canvas giữ cho mình khi đang focus (mặc định [`KeyCapture::NONE`];
    /// terminal: [`KeyCapture::ALL`], để Tab, Escape, mũi tên... tới chương trình chạy trong nó). Phím tắt cấp
    /// app và hợp phím thoát focus (mặc định `Ctrl+Shift+F6`) vẫn chạy trước, nên người dùng không bị nhốt.
    #[must_use]
    pub fn key_capture(mut self, k: KeyCapture) -> Self {
        self.key_capture = k;
        self
    }

    /// Experimental: Vùng con trỏ nhập, toạ độ **cục bộ**. UI đổi sang toạ độ tuyệt đối và báo cho IME khi
    /// canvas có focus và giá trị đổi.
    #[must_use]
    pub fn ime_cursor_area(mut self, local: Rect) -> Self {
        self.ime_area = Some(local);
        self
    }

    /// Experimental: Hình con trỏ khi con trỏ ở trên canvas (terminal: `CursorIcon::Text`). Hình khác mặc định
    /// cũng làm canvas không có bộ nhận thành đích của con trỏ (hover).
    #[must_use]
    pub fn cursor(mut self, c: CursorIcon) -> Self {
        self.cursor = c;
        self
    }

    /// Experimental: Khoá vẽ lại (mặc định 0). Painter chạy lại khi khoá khác lần chạy gần nhất; đây là cách
    /// **duy nhất** để app ép painter chạy lại. Đặt khoá theo mọi thứ painter đọc từ trạng thái app (ví dụ
    /// `hash(grid_generation, cursor_on)`).
    #[must_use]
    pub fn paint_key(mut self, key: u64) -> Self {
        self.paint_key = key;
        self
    }

    /// Canvas có nhận focus không (mặc định theo có `on_event` hay không).
    pub(crate) fn is_focusable(&self) -> bool {
        self.focusable.unwrap_or(self.on_event.is_some())
    }

    /// Canvas có bộ nhận không: sự kiện chỉ **được giao** khi có, và chỉ điều đã giao mới được ghi là "đã báo" (quy
    /// tắc ghi-sau-khi-giao của [`CanvasLife`]).
    pub(crate) fn listens(&self) -> bool {
        self.on_event.is_some()
    }

    /// Gọi bộ nhận sự kiện (nếu có).
    pub(crate) fn emit(&self, event: CanvasEvent) -> Option<Msg> {
        self.on_event.as_ref().and_then(|f| f.call(event))
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Phần tử canvas, layout mặc định `Fill × Fill`.
    pub fn canvas(c: Canvas<Msg>) -> Self {
        Self::new(ElementKind::Canvas { canvas: c }).fill()
    }
}

// ---------------------------------------------------------------------------------------------
// Vẽ
// ---------------------------------------------------------------------------------------------

/// Phần chung có diện tích dương của hai hình chữ nhật.
fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let x1 = a.origin.x.max(b.origin.x);
    let y1 = a.origin.y.max(b.origin.y);
    let x2 = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let y2 = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    (x2 > x1 && y2 > y1).then(|| Rect::new(Point::new(x1, y1), Size::new(x2 - x1, y2 - y1)))
}

/// Khoá bộ nhớ đệm: mọi đầu vào của painter (K2, K3, K4, K5, K6, K7 và `window_focused`).
///
/// `text_generation` (K6) là giá trị không trong suốt của engine: chỉ so bằng/khác với lần painter chạy gần nhất.
#[derive(Debug, Clone, PartialEq)]
struct CacheKey {
    paint_key: u64,
    rect: Rect,
    scale_factor: f32,
    theme: Theme,
    text_generation: u64,
    focused: bool,
    hovered: bool,
    pressed: bool,
    window_focused: bool,
}

/// Một **đời** của widget: id cùng thế hệ mà `UiRuntime::reconcile` cấp khi widget xuất hiện hoặc bị đặt lại (đổi
/// loại, hoặc có tổ tiên đổi loại, kể cả khi chính nó giữ id và loại). Hai đời cùng id là hai widget khác nhau: mọi
/// trạng thái theo canvas được khoá theo đời, không theo id (vòng đời ở `changes/U-CANVAS.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Life {
    pub(crate) id: WidgetId,
    pub(crate) generation: u64,
}

/// Dữ liệu vẽ giữ theo từng canvas, của **một** đời (`generation`): đời khác cùng id không bao giờ đọc được nó.
#[derive(Debug, Clone)]
struct Slot {
    generation: u64,
    /// Lệnh vẽ của lần painter chạy gần nhất, kèm khoá của lần đó. `Arc` (bất biến) để clone bảng khi clone runtime
    /// không sao chép primitive; ghi mới luôn thay cả `Arc`, không sửa danh sách đang dùng chung.
    cached: Option<(CacheKey, Arc<DisplayList>)>,
    /// Cỡ và scale của lần `Resized` gần nhất **đã giao** cho bộ nhận của đời này (ghi sau khi giao; canvas chưa có bộ
    /// nhận thì không ghi, nên bộ nhận gắn sau nhận `Resized` của cỡ lúc đó).
    last_size: Option<(Size, f32)>,
    /// Vùng IME (tuyệt đối) của canvas mà host **đã nhận** ở lần gần nhất (ghi sau khi báo được): để biết vùng **của
    /// chính nó** có đổi không. Vùng host thực sự đang giữ nằm ở `InputState::ime_area`, chung với `UiCx` (trạng thái
    /// của cửa sổ, không của canvas).
    last_ime: Option<Rect>,
}

impl Slot {
    fn new(generation: u64) -> Self {
        Self {
            generation,
            cached: None,
            last_size: None,
            last_ime: None,
        }
    }
}

/// Mục của đời `life` (mục của đời cũ cùng id bị thay bằng mục trống).
fn slot_of<'a>(slots: &'a mut HashMap<WidgetId, Slot>, life: &Life) -> &'a mut Slot {
    let slot = slots
        .entry(life.id.clone())
        .or_insert_with(|| Slot::new(life.generation));
    if slot.generation != life.generation {
        *slot = Slot::new(life.generation);
    }
    slot
}

/// Đời đã được báo trạng thái gần nhất, để mỗi chuyển trạng thái được phát đúng một lần dù xảy ra ở đường nào (nhấp,
/// Tab, `UiCx::focus`, chốt khung).
///
/// Ghi **sau khi giao** (quy tắc của [`CanvasLife`]): một đời chỉ được ghi vào đây khi nó có bộ nhận lúc trạng thái
/// được báo (với `focus`: khi `FocusGained` đã tới bộ nhận). Canvas chưa có bộ nhận thì không được ghi, nên lần đồng
/// bộ đầu tiên sau khi app gắn `on_event` (cùng đời) báo trạng thái hiện tại (`FocusGained` nếu đang focus). Mất trạng
/// thái thì luôn xoá: thông báo mất tới bộ nhận đời đó có lúc ấy, không có thì không ai cần nghe.
#[derive(Debug, Clone, Default)]
pub(crate) struct Seen {
    /// Bộ nhận đã nhận `FocusGained` mà chưa nhận `FocusLost`. Phím, chữ và IME chỉ giao cho đời này.
    pub(crate) focus: Option<Life>,
    /// Đang hover và có bộ nhận lúc được ghi (sẽ nhận `PointerLeft`; vào thì lặng lẽ).
    pub(crate) hover: Option<Life>,
    /// Đang giữ capture và có bộ nhận lúc được ghi (mất mà không do người dùng nhả thì nhận `CaptureLost`).
    pub(crate) capture: Option<Life>,
}

/// Vòng đời của chuỗi nhấp (nhấp đúp...), **một** máy trạng thái với **một** hàm chuyển ([`CanvasLife::click_step`]).
/// Với hàng danh sách ([`CountOn::Complete`], số đếm quyết định thông điệp lúc nhả) chuỗi chỉ **tăng** khi một cú nhấp
/// **hoàn tất** (nhả trong đúng đích đã nhấn): lần nhấn chỉ ghi số đếm *dự kiến* (`Pressed`), nên cú nhấn bị huỷ không bao
/// giờ để lại gì cho lần nhấp sau. Canvas có bộ nhận, nút và thanh tab ([`CountOn::Press`]) giữ hợp đồng của
/// `CanvasEvent::PointerButton` (U-CANVAS): đếm theo **lần nhấn** như hệ điều hành, nên lần nhấn là `Completed` ngay.
///
/// | Trạng thái         | Sự kiện                                    | Trạng thái kế                 | Ghi chú |
/// |--------------------|--------------------------------------------|-------------------------------|---------|
/// | bất kỳ             | `Press(t, Complete)`, đang `Completed(t, n)` | `Pressed(t, n + 1)`          | huỷ hẹn giờ của `Completed` |
/// | bất kỳ             | `Press(t, Complete)`, còn lại              | `Pressed(t, 1)`               | nhấn khi đang `Pressed` (nhả bị mất) huỷ lần nhấn cũ |
/// | bất kỳ             | `Press(t, Press)`                          | `Completed(t, n, hẹn 500 ms)` | `n` như trên; hết ngân sách hẹn giờ: `Idle` |
/// | `Pressed(t, n)`    | `Complete(t)`                              | `Completed(t, n, hẹn 500 ms)` | hết ngân sách hẹn giờ: `Idle` (cú nhấp này vẫn tính) |
/// | `Pressed(khác, _)` | `Complete(t)`                              | `Idle`                        | không phải cú nhấp |
/// | `Idle`, `Completed`| `Complete(t)`                              | không đổi                     | canvas đã đếm lúc nhấn |
/// | `Pressed`          | `CancelPress`                              | `Idle`                        | nhả ra ngoài đích |
/// | `Idle`, `Completed`| `CancelPress`                              | không đổi                     | |
/// | bất kỳ             | `Cut`                                      | `Idle`                        | nhấn đích không đếm nhấp hay thanh cuộn, mất focus cửa sổ, chạy lại engine |
/// | bất kỳ             | `Lost(ids)`, đích có trong `ids`           | `Idle`                        | đích mất đời (gỡ, đặt lại) hoặc mất capture lúc đang nhấn (vô hiệu, modal mở, cuộn khỏi khung) |
/// | `Completed(.., h)` | `Expire(h)`                                | `Idle`                        | hẹn giờ 500 ms bắn; `Pressed` không có hẹn giờ |
///
/// **Thứ tự hẹn giờ (huỷ → tạo)**: mọi bước đổi hẹn giờ đều `cancel` hẹn giờ cũ rồi mới `arm` hẹn giờ thay thế ([`ClickTimers`]),
/// vì hẹn giờ cũ còn chiếm một chỗ của ngân sách hẹn giờ ở host. `arm` thất bại (hết ngân sách) thì chuỗi về `Idle`, cú nhấp
/// vừa tính vẫn trả số đếm, và không còn hẹn giờ mồ côi nào: hẹn giờ cũ đã huỷ, mới không có. Áp cho mọi widget dùng chung
/// cơ chế (canvas, nút, thanh tab, hàng danh sách).
///
/// Huỷ luôn về `Idle`, không về chuỗi trước: hẹn giờ của chuỗi trước đã bị huỷ lúc nhấn (nó có thể đã hết hạn lúc nhả),
/// và một lần nhấn bị ngắt không phải là nhịp của nhấp đúp. Sai về phía an toàn: không bao giờ kích hoạt nhầm.
#[derive(Debug, Clone, Default)]
enum ClickChain {
    #[default]
    Idle,
    Pressed {
        target: Life,
        count: u32,
    },
    Completed {
        target: Life,
        count: u32,
        timer: TimerId,
    },
}

/// Lần nhấn của một đích được đếm vào chuỗi lúc nào.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CountOn {
    /// Khi cú nhấp hoàn tất (nhả trong đích): hàng danh sách.
    Complete,
    /// Ngay lúc nhấn: canvas có bộ nhận (hợp đồng U-CANVAS), nút, thanh tab.
    Press,
}

/// Sự kiện của máy trạng thái chuỗi nhấp ([`ClickChain`]).
#[derive(Debug)]
pub(crate) enum ClickStep<'a> {
    /// Nhấn nút chính trên đích đếm nhấp.
    Press(&'a Life, CountOn),
    /// Nhả nút chính trong đúng đích đã nhấn.
    Complete(&'a Life),
    /// Lần nhấn đang giữ bị huỷ nhưng chuỗi đã hoàn tất (nếu có) không bị đụng: nhả ra ngoài đích.
    CancelPress,
    /// Cắt cả chuỗi.
    Cut,
    /// Các id mất đời hoặc mất capture (gỡ, đặt lại, vô hiệu, modal mở, cuộn khỏi khung): chuỗi trên chúng về `Idle`.
    Lost(&'a [WidgetId]),
    /// Hẹn giờ nhấp đúp đã bắn.
    Expire(TimerId),
}

/// Hẹn giờ 500 ms của chuỗi nhấp ở host, do nơi gọi [`CanvasLife::click_step`] cấp. Hàm chuyển **luôn** `cancel` hẹn giờ của
/// chuỗi cũ **trước** khi `arm` hẹn giờ thay thế: hẹn giờ cũ còn chiếm một chỗ của ngân sách nên xin trước khi huỷ thì
/// hết chỗ oan (lần nhấn kế tiếp bị tính lại từ 1 dù có thể dùng lại chỗ đó).
pub(crate) trait ClickTimers {
    /// Huỷ hẹn giờ của chuỗi cũ (đã bị bỏ khỏi chuỗi).
    fn cancel(&mut self, timer: TimerId);
    /// Hẹn giờ 500 ms mới, `None` nếu hết ngân sách hẹn giờ.
    fn arm(&mut self) -> Option<TimerId>;
}

/// [`ClickTimers`] của `retire`: không có host trong tay, nên chỉ gom hẹn giờ cần huỷ; không bao giờ xin hẹn giờ mới.
struct RetiredTimers(Vec<TimerId>);

impl ClickTimers for RetiredTimers {
    fn cancel(&mut self, timer: TimerId) {
        self.0.push(timer);
    }
    fn arm(&mut self) -> Option<TimerId> {
        None
    }
}

/// [`ClickTimers`] cho bước không xin hẹn giờ mà hẹn giờ cũ (nếu có) không cần huỷ ở host: `Expire` (đã bắn) và chạy lại engine
/// (hẹn giờ thuộc engine cũ).
pub(crate) struct NoTimers;

impl ClickTimers for NoTimers {
    fn cancel(&mut self, _: TimerId) {}
    fn arm(&mut self) -> Option<TimerId> {
        None
    }
}

/// Mọi trạng thái gắn theo đời canvas, ở **một** chỗ, với **một** hàm kết thúc đời ([`CanvasLife::retire`]):
///
/// | Trạng thái | Trường |
/// |---|---|
/// | bộ nhớ đệm lệnh vẽ (K1–K8), cỡ đã giao (`Resized`), vùng IME host đã nhận từ canvas | `slots` (theo đời) |
/// | focus/hover/capture đã báo | `seen` |
/// | chuỗi nhấp (mọi widget tương tác: một chuỗi mỗi cửa sổ; widget bị đặt lại là widget mới, dù là nút) | `click` |
/// | thông báo mất trạng thái còn chờ giao cho bộ nhận của đời cũ (và `CaptureLost` của lần nhả bị mất) | `farewells` |
/// | hẹn giờ nhấp đúp của chuỗi đã bị kết thúc, chờ `UiApp` huỷ ở host | `retired_timers` |
///
/// **Ghi sau khi giao** (một quy tắc cho mọi trạng thái "đã báo": `seen`, cỡ đã báo, vùng IME đã báo): chỉ ghi điều đã
/// thực sự tới nơi nhận (bộ nhận của đời, hoặc host với vùng IME). Không giao được (canvas chưa có `on_event`, host từ
/// chối) thì không ghi, nên lần sau báo lại; nhờ vậy bộ nhận gắn vào giữa đời (cùng đời) nhận đủ trạng thái hiện tại
/// (`FocusGained` nếu đang focus, `Resized` của cỡ hiện tại) trước mọi phím. Mất trạng thái thì luôn xoá. Bảng
/// "Gắn/gỡ bộ nhận" ở `changes/U-CANVAS.md`.
///
/// Nằm trong `UiRuntime` nên đi theo giao dịch dựng khung: `reconcile` chạy trên bản clone của runtime và gọi
/// `retire` ngay khi biết id nào bị gỡ hoặc đặt lại; khung lỗi bỏ bản clone nên bản đã chốt không bị đụng. Mỗi bản
/// runtime **sở hữu** bảng của nó (vòng đời L6): `Clone` sao chép bảng (lệnh vẽ nằm trong `Arc` bất biến nên không
/// sao chép primitive). `slots` nằm dưới `Mutex` vì `paint` chỉ nhận `&UiRuntime`; khoá không bao giờ được giữ khi
/// gọi mã của app.
#[derive(Debug, Default)]
pub(crate) struct CanvasLife {
    slots: Mutex<HashMap<WidgetId, Slot>>,
    pub(crate) seen: Seen,
    chain: ClickChain,
    click_count: u32,
    farewells: Vec<(Life, CanvasEvent)>,
    retired_timers: Vec<TimerId>,
}

impl Clone for CanvasLife {
    fn clone(&self) -> Self {
        Self {
            slots: Mutex::new(self.slots().clone()),
            seen: self.seen.clone(),
            chain: self.chain.clone(),
            click_count: self.click_count,
            farewells: self.farewells.clone(),
            retired_timers: self.retired_timers.clone(),
        }
    }
}

impl CanvasLife {
    fn slots(&self) -> MutexGuard<'_, HashMap<WidgetId, Slot>> {
        // Chỉ chứa dữ liệu thuần; khoá bị đầu độc (một luồng khác panic) vẫn dùng được.
        self.slots.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ảnh chụp có thứ tự ổn định của mọi trạng thái theo đời canvas (test: `UiRuntime::fingerprint`).
    #[cfg(test)]
    pub(crate) fn fingerprint(&self) -> String {
        let mut slots: Vec<String> = self
            .slots()
            .iter()
            .map(|(id, slot)| format!("{id} {slot:?}"))
            .collect();
        slots.sort();
        format!(
            "slots={slots:?} seen={:?} chain={:?} clicks={} farewells={:?} timers={:?}",
            self.seen, self.chain, self.click_count, self.farewells, self.retired_timers
        )
    }

    /// Kết thúc đời của mọi id trong `gone` (bị gỡ hoặc bị đặt lại ở lần `reconcile` này), **tất cả cùng lúc**:
    /// - lệnh vẽ, cỡ đã giao và vùng IME đã báo bị quên (đời mới là canvas mới: painter chạy, `Resized` lại);
    /// - focus/hover/capture đã báo của đời cũ thành thông báo `CaptureLost`, `PointerLeft`, `FocusLost` (thứ tự đó)
    ///   chờ giao cho bộ nhận **của đời cũ** ([`CanvasLife::next_farewell`]), và không còn là "đã báo": đời mới cùng
    ///   id bắt đầu từ trạng thái chưa báo gì;
    /// - chuỗi nhấp trên đời cũ bị huỷ (lần nhấn kế tiếp là lần 1), hẹn giờ của nó chờ huỷ ở host
    ///   ([`CanvasLife::take_retired_timers`]).
    pub(crate) fn retire(&mut self, gone: &[WidgetId]) {
        if gone.is_empty() {
            return;
        }
        {
            let mut slots = self.slots();
            for id in gone {
                slots.remove(id);
            }
        }
        let ended = |life: &Option<Life>| life.as_ref().is_some_and(|l| gone.contains(&l.id));
        for (seen, event) in [
            (&mut self.seen.capture, CanvasEvent::CaptureLost),
            (&mut self.seen.hover, CanvasEvent::PointerLeft),
            (&mut self.seen.focus, CanvasEvent::FocusLost),
        ] {
            if ended(seen)
                && let Some(life) = seen.take()
            {
                self.farewells.push((life, event));
            }
        }
        self.click_lost(gone);
    }

    /// Đích của chuỗi nhấp thuộc `gone` mất đời hoặc mất capture: chuỗi về `Idle`. Không có host trong tay, nên hẹn giờ của chuỗi
    /// bị bỏ chờ `UiApp` huỷ ở host khi khung chốt ([`CanvasLife::take_retired_timers`]); không xin hẹn giờ mới.
    pub(crate) fn click_lost(&mut self, gone: &[WidgetId]) {
        let mut retired = RetiredTimers(Vec::new());
        self.click_step(ClickStep::Lost(gone), &mut retired);
        self.retired_timers.extend(retired.0);
    }

    /// Mọi thông báo mất trạng thái còn chờ, theo thứ tự (test).
    #[cfg(test)]
    pub(crate) fn take_farewells(&mut self) -> Vec<(Life, CanvasEvent)> {
        std::mem::take(&mut self.farewells)
    }

    /// Thông báo mất trạng thái kế tiếp, theo thứ tự đã xếp (`retire`: `CaptureLost`, `PointerLeft`, `FocusLost`): cổng
    /// giao (`dispatch::next_transition`) giao từng cái cho bộ nhận của đúng đời đó, mỗi cái rồi `on_message` của nó.
    pub(crate) fn next_farewell(&mut self) -> Option<(Life, CanvasEvent)> {
        (!self.farewells.is_empty()).then(|| self.farewells.remove(0))
    }

    /// Xếp một thông báo mất trạng thái cho đời `life` (còn trong cây) sau các thông báo đang chờ: lần nhấn mới bắt lại
    /// đúng canvas vừa mất lần nhả (`CaptureLost`, `dispatch`), thứ mà so trạng thái đã báo với runtime không thấy.
    pub(crate) fn farewell(&mut self, life: Life, event: CanvasEvent) {
        self.farewells.push((life, event));
    }

    /// Còn thông báo mất trạng thái chờ giao không (chỉ hỏi, không lấy).
    pub(crate) fn has_farewells(&self) -> bool {
        !self.farewells.is_empty()
    }

    /// Hẹn giờ nhấp đúp của các chuỗi đã bị `retire` huỷ: `UiApp` huỷ chúng ở host khi khung đã chốt.
    pub(crate) fn take_retired_timers(&mut self) -> Vec<TimerId> {
        std::mem::take(&mut self.retired_timers)
    }

    /// **Hàm chuyển duy nhất** của chuỗi nhấp (bảng ở [`ClickChain`]); mọi chỗ đụng chuỗi đều đi qua đây. Hẹn giờ của chuỗi
    /// cũ luôn được `timers.cancel` **trước** khi `timers.arm` xin hẹn giờ 500 ms thay thế (khi một cú nhấp được tính; `arm`
    /// chỉ được gọi khi cần, `None` nếu hết ngân sách thì chuỗi về `Idle` và không còn hẹn giờ nào). Trả số đếm (`Press`: của
    /// lần nhấn, dự kiến với `CountOn::Complete`; `Complete`: của cú nhấp vừa hoàn tất, `None` nếu không phải cú nhấp).
    pub(crate) fn click_step(
        &mut self,
        step: ClickStep<'_>,
        timers: &mut impl ClickTimers,
    ) -> Option<u32> {
        let previous = std::mem::take(&mut self.chain);
        let old = match &previous {
            ClickChain::Completed { timer, .. } => Some(*timer),
            ClickChain::Idle | ClickChain::Pressed { .. } => None,
        };
        match step {
            ClickStep::Press(target, on) => {
                let count = match &previous {
                    ClickChain::Completed {
                        target: last,
                        count,
                        ..
                    } if last == target => count.saturating_add(1),
                    _ => 1,
                };
                self.click_count = count;
                // Huỷ trước, xin sau: thứ tự này là hợp đồng của hàm.
                if let Some(timer) = old {
                    timers.cancel(timer);
                }
                match on {
                    CountOn::Complete => {
                        self.chain = ClickChain::Pressed {
                            target: target.clone(),
                            count,
                        };
                    }
                    CountOn::Press => {
                        if let Some(timer) = timers.arm() {
                            self.chain = ClickChain::Completed {
                                target: target.clone(),
                                count,
                                timer,
                            };
                        }
                    }
                }
                Some(count)
            }
            ClickStep::Complete(target) => match previous {
                ClickChain::Pressed {
                    target: pressed,
                    count,
                } if pressed == *target => {
                    // `Pressed` không có hẹn giờ: không có gì để huỷ trước khi xin.
                    if let Some(timer) = timers.arm() {
                        self.chain = ClickChain::Completed {
                            target: pressed,
                            count,
                            timer,
                        };
                    }
                    Some(count)
                }
                ClickChain::Pressed { .. } => None,
                other @ (ClickChain::Idle | ClickChain::Completed { .. }) => {
                    self.chain = other;
                    None
                }
            },
            ClickStep::CancelPress => {
                if !matches!(previous, ClickChain::Pressed { .. }) {
                    self.chain = previous;
                }
                None
            }
            ClickStep::Cut => {
                if let Some(timer) = old {
                    timers.cancel(timer);
                }
                None
            }
            ClickStep::Lost(gone) => {
                let ended = match &previous {
                    ClickChain::Idle => false,
                    ClickChain::Pressed { target, .. } | ClickChain::Completed { target, .. } => {
                        gone.contains(&target.id)
                    }
                };
                if ended {
                    if let Some(timer) = old {
                        timers.cancel(timer);
                    }
                } else {
                    self.chain = previous;
                }
                None
            }
            ClickStep::Expire(id) => {
                // Hẹn giờ đã bắn: không còn gì để huỷ ở host.
                if old != Some(id) {
                    self.chain = previous;
                }
                None
            }
        }
    }

    /// Số lần nhấp liên tiếp của lần nhấn gần nhất (0 nếu chưa nhấn lần nào).
    pub(crate) fn click_count(&self) -> u32 {
        self.click_count
    }

    /// Lệnh vẽ đã giữ của đời `life` nếu khoá khớp (clone).
    fn hit(&self, life: &Life, key: &CacheKey) -> Option<DisplayList> {
        let slots = self.slots();
        let slot = slots.get(&life.id)?;
        match slot.cached.as_ref() {
            Some((cached, list)) if slot.generation == life.generation && cached == key => {
                Some(DisplayList::clone(list))
            }
            _ => None,
        }
    }

    fn put(&self, life: &Life, key: CacheKey, list: DisplayList) {
        slot_of(&mut self.slots(), life).cached = Some((key, Arc::new(list)));
    }

    /// Giữ lại các canvas mà `keep` trả `true`; mục còn lại (widget không còn là canvas trong layout) bị bỏ.
    pub(crate) fn retain(&self, keep: impl Fn(&WidgetId) -> bool) {
        self.slots().retain(|id, _| keep(id));
    }

    /// Số canvas đang có mục.
    #[cfg(test)]
    fn len(&self) -> usize {
        self.slots().len()
    }

    /// Mục của đời `life`, nếu có (không tạo mục: hỏi không phải ghi).
    fn read<T>(&self, life: &Life, f: impl FnOnce(&Slot) -> T) -> Option<T> {
        let slots = self.slots();
        slots
            .get(&life.id)
            .filter(|slot| slot.generation == life.generation)
            .map(f)
    }

    /// Cỡ do layout cấp cho đời `life`: `Resized` nếu khác cỡ đã **giao** cho đời này (lần đầu cũng phát). Chỉ hỏi,
    /// không ghi: người gọi giao cho bộ nhận rồi mới ghi ([`CanvasLife::size_delivered`]).
    pub(crate) fn size_event(
        &self,
        life: &Life,
        size: Size,
        scale_factor: f32,
    ) -> Option<CanvasEvent> {
        let last = self.read(life, |slot| slot.last_size).flatten();
        if last.is_some_and(|last| same_bits(last, (size, scale_factor))) {
            return None;
        }
        Some(CanvasEvent::Resized { size, scale_factor })
    }

    /// `Resized { size, scale_factor }` đã tới bộ nhận của đời `life`.
    pub(crate) fn size_delivered(&self, life: &Life, size: Size, scale_factor: f32) {
        slot_of(&mut self.slots(), life).last_size = Some((size, scale_factor));
    }

    /// Như `dispatch::next_transition` làm với canvas có bộ nhận: hỏi, và nếu có `Resized` thì coi như đã giao.
    #[cfg(test)]
    fn resized(&self, life: &Life, size: Size, scale_factor: f32) -> Option<CanvasEvent> {
        let event = self.size_event(life, size, scale_factor)?;
        self.size_delivered(life, size, scale_factor);
        Some(event)
    }

    /// Như `dispatch::canvas_ime` làm khi host nhận vùng: hỏi, và nếu vùng đổi thì coi như host đã nhận.
    #[cfg(test)]
    fn ime_reported(&self, life: &Life, area: Rect) -> bool {
        let changed = self.ime_changed(life, area);
        if changed {
            self.ime_delivered(life, area);
        }
        changed
    }

    /// Vùng IME tuyệt đối mà đời `life` muốn báo có khác vùng host đã nhận từ nó lần trước không (canvas đổi ý, hoặc
    /// lần đầu/sau [`CanvasLife::ime_forget`]): `true` thì cần thử báo host. Chỉ hỏi, không ghi: việc gửi và việc "host
    /// đang giữ gì" là của `dispatch::report_ime_area` (trạng thái chung với app); báo được thì người gọi ghi
    /// ([`CanvasLife::ime_delivered`]), host từ chối thì không ghi nên lần sau thử lại.
    pub(crate) fn ime_changed(&self, life: &Life, area: Rect) -> bool {
        self.read(life, |slot| slot.last_ime) != Some(Some(area))
    }

    /// Host đã nhận (hoặc đang giữ đúng) vùng IME `area` của đời `life`.
    pub(crate) fn ime_delivered(&self, life: &Life, area: Rect) {
        slot_of(&mut self.slots(), life).last_ime = Some(area);
    }

    /// Quên vùng IME host đã nhận từ **mọi** đời: host vừa được thay (`dispatch::host_replaced`), host mới chưa nhận
    /// vùng nào, nên canvas đang focus báo lại vùng của nó ở lần kế.
    pub(crate) fn forget_host_ime(&self) {
        for slot in self.slots().values_mut() {
            slot.last_ime = None;
        }
    }

    /// Quên vùng IME host đã nhận từ đời `life` (canvas mất focus hoặc bỏ vùng): lần sau xét lại với vùng host đang
    /// giữ lúc đó, nên bên khác đã đặt vùng khác thì canvas đặt lại.
    pub(crate) fn ime_forget(&self, life: &Life) {
        if let Some(slot) = self.slots().get_mut(&life.id)
            && slot.generation == life.generation
        {
            slot.last_ime = None;
        }
    }
}

/// Hai cỡ kèm scale giống hệt từng bit. So bit chứ không dùng `==`: `NaN != NaN` làm một giá trị không hữu hạn
/// bị coi là "luôn khác lần trước", tức `Resized` phát lại mỗi khung (và mỗi `Resized` đòi thêm một khung).
fn same_bits(a: (Size, f32), b: (Size, f32)) -> bool {
    [a.0.width, a.0.height, a.1].map(f32::to_bits) == [b.0.width, b.0.height, b.1].map(f32::to_bits)
}

/// Vẽ canvas của `ctx`: lấy lệnh vẽ từ bộ nhớ đệm hoặc gọi painter, rồi đặt vào một `ClipGroup`.
///
/// Gọi sau khi `paint` đã kiểm rect có diện tích và không bị clip hết; hàm này kiểm lại phần giao để chắc chắn
/// không gọi painter cho vùng rỗng.
///
/// Tiền điều kiện: `runtime` đã `reconcile` cây có canvas này; nếu không, trả [`PaintError::NotReconciled`] và không
/// gọi painter (không có đời thì không có bộ nhớ đệm, painter sẽ chạy mỗi lần vẽ).
pub(crate) fn paint<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    canvas: &Canvas<Msg>,
    env: &PaintEnv<'_>,
    runtime: &UiRuntime,
) -> Result<(), PaintError> {
    let node = ctx.node;
    let rect = node.rect;
    let Some(clip) = node.clip.map_or(Some(rect), |clip| intersect(rect, clip)) else {
        return Ok(());
    };
    let key = CacheKey {
        paint_key: canvas.paint_key,
        rect,
        scale_factor: env.scale_factor,
        theme: *env.theme,
        text_generation: env.text_generation,
        focused: env.focused == Some(&node.id),
        hovered: ctx.hovered,
        pressed: ctx.pressed,
        window_focused: env.window_focused,
    };
    // Widget không có trong runtime (người gọi `paint` chưa `reconcile` cây này) thì không có đời để giữ bộ nhớ đệm,
    // và painter sẽ chạy mỗi lần vẽ: từ chối, không gọi painter.
    let life = runtime
        .life(&node.id)
        .ok_or_else(|| PaintError::NotReconciled(node.id.clone()))?;
    let store = runtime.canvas_life();
    let list = match store.hit(&life, &key) {
        Some(list) => list,
        None => {
            let args = CanvasPaint {
                rect,
                scale_factor: key.scale_factor,
                theme: env.theme,
                focused: key.focused,
                hovered: key.hovered,
                window_focused: key.window_focused,
            };
            let list = (canvas.painter.0)(&args);
            store.put(&life, key, list.clone());
            list
        }
    };
    let group =
        ClipGroup::new(ClipShape::Rect(clip), list).map_err(|e| PaintError::Clip(e.to_string()))?;
    painter.clip_group(group);
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Sự kiện
// ---------------------------------------------------------------------------------------------

/// Ngữ cảnh để đổi một sự kiện cửa sổ thành sự kiện canvas.
#[derive(Debug, Clone, Copy)]
pub(crate) struct EventCtx {
    /// Rect tuyệt đối của canvas (gốc của toạ độ cục bộ).
    pub(crate) rect: Rect,
    /// Canvas có phải đích bàn phím của sự kiện này không. Sự kiện con trỏ không đọc trường này. Với phím, chữ và IME,
    /// `dispatch` đã chọn đích theo quy tắc phím và luôn đặt `true` cho đích đó, nên nó **không** luôn nghĩa là "đang
    /// focus lúc này": lần nhả, lần lặp và chữ đi kèm một lần nhấn tới đích của lần nhấn đó dù focus đã đổi.
    pub(crate) focused: bool,
    /// Phím bổ trợ đang giữ (từ `ModifiersChanged`).
    pub(crate) modifiers: Modifiers,
    /// Số lần nhấn liên tiếp mà dispatch đã đếm cho sự kiện nút chuột này.
    pub(crate) click_count: u8,
}

impl EventCtx {
    fn local(&self, p: Point) -> Point {
        Point::new(p.x - self.rect.origin.x, p.y - self.rect.origin.y)
    }
}

/// Đổi sự kiện cửa sổ thành sự kiện canvas với toạ độ cục bộ. `None` nếu canvas không nhận sự kiện này: `Key`,
/// `TextInput`, `Ime*` và `FocusChanged` chỉ tới canvas là đích bàn phím (`EventCtx::focused`); sự kiện không liên quan
/// tới canvas (và sự kiện chuyển trạng thái do dispatch sinh: `PointerLeft`, `FocusGained`, `FocusLost`, `CaptureLost`,
/// `Resized`) không do hàm này tạo ra.
///
/// Đích bàn phím do `dispatch` chọn, không phải hàm này, và có hai loại:
/// - **độc lập** (lần nhấn phím, `Ime*`, văn bản không đi kèm phím như dán hay IME chốt chữ): canvas đang focus lúc
///   giao, và chỉ khi đời hiện tại của nó đã nhận `FocusGained`;
/// - **đi theo lần nhấn** (lần lặp, lần nhả, `TextInput` đi kèm một lần nhấn): canvas đã nhận lần nhấn cùng phím vật
///   lý, **dù focus đã đổi** giữa lần nhấn và sự kiện này (canvas đó có thể đã nhận `FocusLost`).
pub(crate) fn translate(event: &PlatformEvent, ctx: &EventCtx) -> Option<CanvasEvent> {
    match event {
        PlatformEvent::PointerMoved { position } => Some(CanvasEvent::PointerMoved {
            position: ctx.local(*position),
            modifiers: ctx.modifiers,
        }),
        PlatformEvent::PointerButton {
            button,
            state,
            position,
        } => Some(CanvasEvent::PointerButton {
            button: *button,
            state: *state,
            position: ctx.local(*position),
            click_count: ctx.click_count,
            modifiers: ctx.modifiers,
        }),
        PlatformEvent::Scroll { delta, position } => Some(CanvasEvent::Scroll {
            delta: *delta,
            position: ctx.local(*position),
            modifiers: ctx.modifiers,
        }),
        _ if !ctx.focused => None,
        PlatformEvent::Key {
            key,
            state,
            repeat,
            modifiers,
            ..
        } => Some(CanvasEvent::Key {
            key: key.clone(),
            state: *state,
            repeat: *repeat,
            modifiers: *modifiers,
        }),
        PlatformEvent::TextInput(text) => Some(CanvasEvent::Text(text.clone())),
        PlatformEvent::ImePreedit { text, cursor } => Some(CanvasEvent::ImePreedit {
            text: text.clone(),
            cursor: *cursor,
        }),
        PlatformEvent::ImeEnabled => Some(CanvasEvent::ImeEnabled),
        PlatformEvent::ImeDisabled => Some(CanvasEvent::ImeDisabled),
        PlatformEvent::FocusChanged(focused) => Some(CanvasEvent::WindowFocus(*focused)),
        _ => None,
    }
}

/// Đổi vùng IME cục bộ của canvas sang toạ độ tuyệt đối.
pub(crate) fn ime_area_absolute(rect: Rect, local: Rect) -> Rect {
    Rect::new(
        Point::new(
            rect.origin.x + local.origin.x,
            rect.origin.y + local.origin.y,
        ),
        local.size,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::display_list::RectPrimitive;
    use crate::engine::geometry::Color;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Got(CanvasEvent),
    }

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::new(Point::new(x, y), Size::new(w, h))
    }

    fn id() -> WidgetId {
        WidgetId::root().positional_child(0)
    }

    #[allow(clippy::field_reassign_with_default)] // không dựng `Modifiers` bằng literal
    fn ctx(focused: bool) -> EventCtx {
        let mut modifiers = Modifiers::default();
        modifiers.ctrl = true;
        EventCtx {
            rect: rect(10.0, 20.0, 100.0, 50.0),
            focused,
            modifiers,
            click_count: 2,
        }
    }

    #[test]
    fn pointer_events_use_local_coordinates() {
        let c = ctx(false);
        let moved = translate(
            &PlatformEvent::PointerMoved {
                position: Point::new(15.0, 26.0),
            },
            &c,
        );
        assert_eq!(
            moved,
            Some(CanvasEvent::PointerMoved {
                position: Point::new(5.0, 6.0),
                modifiers: c.modifiers,
            })
        );
        let button = translate(
            &PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state: ButtonState::Pressed,
                position: Point::new(110.0, 70.0),
            },
            &c,
        );
        assert_eq!(
            button,
            Some(CanvasEvent::PointerButton {
                button: PointerButton::Primary,
                state: ButtonState::Pressed,
                position: Point::new(100.0, 50.0),
                click_count: 2,
                modifiers: c.modifiers,
            })
        );
        let scroll = translate(
            &PlatformEvent::Scroll {
                delta: ScrollDelta::Lines { x: 0.0, y: -1.0 },
                position: Point::new(0.0, 0.0),
            },
            &c,
        );
        // Capture: con trỏ ngoài canvas cho toạ độ cục bộ âm, không bị cắt.
        assert_eq!(
            scroll,
            Some(CanvasEvent::Scroll {
                delta: ScrollDelta::Lines { x: 0.0, y: -1.0 },
                position: Point::new(-10.0, -20.0),
                modifiers: c.modifiers,
            })
        );
    }

    #[test]
    fn keyboard_text_and_ime_reach_only_a_focused_canvas() {
        let events = [
            PlatformEvent::key(
                Key::Character("a".to_owned()),
                ButtonState::Pressed,
                false,
                Modifiers::default(),
            ),
            PlatformEvent::TextInput("a".to_owned()),
            PlatformEvent::ImePreedit {
                text: "à".to_owned(),
                cursor: Some((0, 2)),
            },
            PlatformEvent::ImeEnabled,
            PlatformEvent::ImeDisabled,
            PlatformEvent::FocusChanged(false),
        ];
        for event in &events {
            assert_eq!(translate(event, &ctx(false)), None, "{event:?}");
            assert!(translate(event, &ctx(true)).is_some(), "{event:?}");
        }
    }

    #[test]
    fn focused_canvas_gets_each_keyboard_event_unchanged() {
        let c = ctx(true);
        assert_eq!(
            translate(&PlatformEvent::TextInput("xin".to_owned()), &c),
            Some(CanvasEvent::Text("xin".to_owned()))
        );
        assert_eq!(
            translate(
                &PlatformEvent::ImePreedit {
                    text: "à".to_owned(),
                    cursor: Some((0, 2)),
                },
                &c
            ),
            Some(CanvasEvent::ImePreedit {
                text: "à".to_owned(),
                cursor: Some((0, 2)),
            })
        );
        assert_eq!(
            translate(&PlatformEvent::FocusChanged(true), &c),
            Some(CanvasEvent::WindowFocus(true))
        );
        assert_eq!(translate(&PlatformEvent::RedrawRequested, &c), None);
    }

    #[test]
    fn focusable_defaults_to_having_an_event_handler() {
        let plain = Canvas::<Msg>::new(|_| DisplayList::new());
        assert!(!plain.is_focusable());
        let handled = Canvas::new(|_| DisplayList::new()).on_event(|e| Some(Msg::Got(e)));
        assert!(handled.is_focusable());
        assert!(!handled.focusable(false).is_focusable());
        assert!(
            Canvas::<Msg>::new(|_| DisplayList::new())
                .focusable(true)
                .is_focusable()
        );
    }

    #[test]
    fn emit_calls_the_handler_and_passes_its_answer_through() {
        let none = Canvas::<Msg>::new(|_| DisplayList::new());
        assert_eq!(none.emit(CanvasEvent::ImeEnabled), None);
        let c = Canvas::new(|_| DisplayList::new()).on_event(|e| match e {
            CanvasEvent::Text(_) => Some(Msg::Got(e)),
            _ => None,
        });
        assert_eq!(c.emit(CanvasEvent::ImeEnabled), None);
        assert_eq!(
            c.emit(CanvasEvent::Text("a".to_owned())),
            Some(Msg::Got(CanvasEvent::Text("a".to_owned())))
        );
    }

    /// Đời `generation` của canvas `id()`.
    fn life(generation: u64) -> Life {
        Life {
            id: id(),
            generation,
        }
    }

    fn key() -> CacheKey {
        CacheKey {
            paint_key: 0,
            rect: rect(0.0, 0.0, 10.0, 10.0),
            scale_factor: 1.0,
            theme: Theme::light(),
            text_generation: 0,
            focused: false,
            hovered: false,
            pressed: false,
            window_focused: true,
        }
    }

    fn red() -> DisplayList {
        let mut list = DisplayList::new();
        list.push_rect(RectPrimitive::new(
            rect(0.0, 0.0, 1.0, 1.0),
            Color::new(1.0, 0.0, 0.0, 1.0),
        ));
        list
    }

    fn timer() -> TimerId {
        use crate::app::UiHost;
        crate::testing::FakeHost::new()
            .set_timer_after(std::time::Duration::from_millis(500))
            .expect("hẹn được")
    }

    #[test]
    fn resized_is_reported_once_per_change() {
        let store = CanvasLife::default();
        let size = Size::new(80.0, 24.0);
        assert_eq!(
            store.resized(&life(1), size, 1.0),
            Some(CanvasEvent::Resized {
                size,
                scale_factor: 1.0
            }),
            "lần đầu thấy canvas"
        );
        assert_eq!(store.resized(&life(1), size, 1.0), None, "cùng cỡ");
        assert!(
            store
                .resized(&life(1), Size::new(81.0, 24.0), 1.0)
                .is_some()
        );
        assert!(
            store
                .resized(&life(1), Size::new(81.0, 24.0), 1.5)
                .is_some(),
            "đổi scale cũng là đổi"
        );
        let other = Life {
            id: WidgetId::root().positional_child(1),
            generation: 1,
        };
        assert!(store.resized(&other, size, 1.0).is_some(), "theo từng id");
    }

    #[test]
    fn resized_compares_bits_so_a_nan_is_reported_once() {
        let store = CanvasLife::default();
        let size = Size::new(80.0, 24.0);
        assert!(store.resized(&life(1), size, f32::NAN).is_some());
        assert_eq!(
            store.resized(&life(1), size, f32::NAN),
            None,
            "NaN không phải \"luôn khác\""
        );
        let nan_size = Size::new(f32::NAN, 24.0);
        assert!(store.resized(&life(1), nan_size, 1.0).is_some());
        assert_eq!(store.resized(&life(1), nan_size, 1.0), None);
    }

    #[test]
    fn ime_area_is_absolute_and_the_canvas_wants_to_report_only_when_its_own_area_changes() {
        let c = ctx(true);
        let local = rect(4.0, 6.0, 1.0, 10.0);
        let abs = ime_area_absolute(c.rect, local);
        assert_eq!(abs, rect(14.0, 26.0, 1.0, 10.0));
        let store = CanvasLife::default();
        assert!(store.ime_reported(&life(1), abs));
        assert!(
            !store.ime_reported(&life(1), abs),
            "không đổi thì không báo lại"
        );
        assert!(store.ime_reported(&life(1), rect(15.0, 26.0, 1.0, 10.0)));
        store.ime_forget(&life(1));
        assert!(
            store.ime_changed(&life(1), rect(15.0, 26.0, 1.0, 10.0)),
            "đã quên (mất focus, bỏ vùng) thì xét lại"
        );
    }

    /// Ghi sau khi giao (Codex canvas-r4): hỏi cỡ hay vùng IME không ghi gì; chỉ lần giao được mới ghi, nên điều chưa
    /// giao (canvas chưa có bộ nhận, host từ chối) được báo lại ở lần sau.
    #[test]
    fn asking_without_delivering_records_nothing() {
        let store = CanvasLife::default();
        let size = Size::new(80.0, 24.0);
        let area = rect(1.0, 1.0, 1.0, 1.0);
        for _ in 0..2 {
            assert!(store.size_event(&life(1), size, 1.0).is_some());
            assert!(store.ime_changed(&life(1), area));
        }
        assert_eq!(store.len(), 0, "hỏi không tạo mục");
        store.size_delivered(&life(1), size, 1.0);
        store.ime_delivered(&life(1), area);
        assert_eq!(store.size_event(&life(1), size, 1.0), None, "đã giao");
        assert!(!store.ime_changed(&life(1), area), "host đã nhận");
    }

    /// Một đời mới cùng id không bao giờ đọc được lệnh vẽ, cỡ hay vùng IME của đời cũ, kể cả khi không ai gọi `retire`.
    #[test]
    fn a_new_generation_never_reads_the_state_of_the_old_one() {
        let store = CanvasLife::default();
        let size = Size::new(10.0, 10.0);
        let area = rect(1.0, 1.0, 1.0, 1.0);
        store.put(&life(1), key(), red());
        store.resized(&life(1), size, 1.0);
        store.ime_reported(&life(1), area);
        assert_eq!(store.hit(&life(2), &key()), None, "lệnh vẽ của đời cũ");
        assert!(
            store.resized(&life(2), size, 1.0).is_some(),
            "cỡ của đời cũ"
        );
        assert!(store.ime_changed(&life(2), area), "vùng IME của đời cũ");
        assert_eq!(store.hit(&life(1), &key()), None, "đời cũ đã bị thay");
    }

    /// `retire` kết thúc mọi trạng thái của đời cũ cùng lúc (vòng đời ở `changes/U-CANVAS.md`).
    #[test]
    fn retire_ends_every_state_of_the_old_life_at_once() {
        let mut store = CanvasLife::default();
        let size = Size::new(10.0, 10.0);
        let area = rect(1.0, 1.0, 1.0, 1.0);
        let other = Life {
            id: WidgetId::root().positional_child(1),
            generation: 7,
        };
        store.put(&life(1), key(), red());
        store.put(&other, key(), red());
        store.resized(&life(1), size, 1.0);
        store.ime_reported(&life(1), area);
        store.seen = Seen {
            focus: Some(life(1)),
            hover: Some(life(1)),
            capture: Some(life(1)),
        };
        let t = timer();
        press(&mut store, &life(1));
        assert_eq!(complete(&mut store, &life(1), Some(t)), Some(1));

        store.retire(&[id()]);
        assert_eq!(store.hit(&life(1), &key()), None, "lệnh vẽ");
        assert!(store.resized(&life(1), size, 1.0).is_some(), "cỡ");
        assert!(store.ime_changed(&life(1), area), "vùng IME");
        assert_eq!(
            store.take_farewells(),
            [
                (life(1), CanvasEvent::CaptureLost),
                (life(1), CanvasEvent::PointerLeft),
                (life(1), CanvasEvent::FocusLost),
            ],
            "mất trạng thái giao cho đời cũ, theo thứ tự"
        );
        assert!(store.take_farewells().is_empty(), "một lần");
        assert!(
            store.seen.focus.is_none()
                && store.seen.hover.is_none()
                && store.seen.capture.is_none()
        );
        assert_eq!(store.take_retired_timers(), [t], "hẹn của chuỗi nhấp");
        assert_eq!(press(&mut store, &life(1)), 1, "chuỗi nhấp đã huỷ");
        assert_eq!(
            store.hit(&other, &key()),
            Some(red()),
            "id khác không bị đụng"
        );
    }

    /// Host hẹn giờ giả: ghi thứ tự `cancel`/`arm`, cấp `next` cho lần `arm` kế (`None`: hết ngân sách).
    #[derive(Default)]
    struct Timers {
        next: Option<TimerId>,
        log: Vec<String>,
    }

    impl Timers {
        fn with(next: Option<TimerId>) -> Self {
            Self {
                next,
                log: Vec::new(),
            }
        }

        fn cancelled(&self) -> Vec<String> {
            self.log
                .iter()
                .filter(|op| op.starts_with("cancel"))
                .cloned()
                .collect()
        }
    }

    impl ClickTimers for Timers {
        fn cancel(&mut self, timer: TimerId) {
            self.log.push(format!("cancel {timer:?}"));
        }
        fn arm(&mut self) -> Option<TimerId> {
            let timer = self.next.take();
            self.log.push(format!("arm {}", timer.is_some()));
            timer
        }
    }

    fn press(store: &mut CanvasLife, target: &Life) -> u32 {
        store
            .click_step(
                ClickStep::Press(target, CountOn::Complete),
                &mut Timers::default(),
            )
            .expect("đích đếm nhấp")
    }

    fn press_counted(store: &mut CanvasLife, target: &Life, timer: Option<TimerId>) -> u32 {
        store
            .click_step(
                ClickStep::Press(target, CountOn::Press),
                &mut Timers::with(timer),
            )
            .expect("đích đếm nhấp")
    }

    fn complete(store: &mut CanvasLife, target: &Life, timer: Option<TimerId>) -> Option<u32> {
        store.click_step(ClickStep::Complete(target), &mut Timers::with(timer))
    }

    /// Bước không xin hẹn giờ: trả các hẹn giờ đã huỷ.
    fn step(store: &mut CanvasLife, step: ClickStep<'_>) -> Vec<String> {
        let mut timers = Timers::default();
        store.click_step(step, &mut timers);
        timers.cancelled()
    }

    #[test]
    fn a_click_chain_counts_on_the_same_life_only() {
        let mut store = CanvasLife::default();
        let t = timer();
        assert_eq!(press(&mut store, &life(1)), 1);
        assert_eq!(complete(&mut store, &life(1), Some(t)), Some(1));
        assert_eq!(press(&mut store, &life(1)), 2, "cùng đời: đếm tiếp");
        assert_eq!(complete(&mut store, &life(1), Some(t)), Some(2));
        assert_eq!(press(&mut store, &life(2)), 1, "đời mới cùng id: về 1");
        assert_eq!(complete(&mut store, &life(2), Some(t)), Some(1));
        step(&mut store, ClickStep::Expire(t));
        assert_eq!(press(&mut store, &life(2)), 1, "hết hạn");
        assert_eq!(store.click_count(), 1);
    }

    #[test]
    fn only_a_completed_press_extends_the_chain() {
        let t = timer();
        // Nhấn rồi nhả ra ngoài: lần nhấn kế tiếp là lần 1.
        let mut store = CanvasLife::default();
        press(&mut store, &life(1));
        step(&mut store, ClickStep::CancelPress);
        assert_eq!(press(&mut store, &life(1)), 1);
        // Nhả trên đích khác với đích đã nhấn: không phải cú nhấp, chuỗi về `Idle`.
        let mut store = CanvasLife::default();
        press(&mut store, &life(1));
        assert_eq!(complete(&mut store, &life(2), Some(t)), None);
        assert_eq!(press(&mut store, &life(1)), 1);
        // Chuỗi đang mở rồi nhấn lần hai bị huỷ: về `Idle` chứ không về chuỗi cũ (hẹn giờ cũ đã trả lúc nhấn).
        let mut store = CanvasLife::default();
        press(&mut store, &life(1));
        complete(&mut store, &life(1), Some(t));
        let mut timers = Timers::default();
        let second = store.click_step(ClickStep::Press(&life(1), CountOn::Complete), &mut timers);
        assert_eq!(second, Some(2));
        assert_eq!(
            timers.cancelled(),
            [format!("cancel {t:?}")],
            "hẹn của chuỗi cũ bị huỷ lúc nhấn"
        );
        step(&mut store, ClickStep::CancelPress);
        assert_eq!(press(&mut store, &life(1)), 1);
        // Nhấn khi đang `Pressed` (nhả bị mất): huỷ lần nhấn cũ, không cộng dồn.
        let mut store = CanvasLife::default();
        press(&mut store, &life(1));
        assert_eq!(press(&mut store, &life(1)), 1);
        // Hết ngân sách hẹn giờ: cú nhấp này vẫn tính, nhưng chuỗi không mở.
        let mut store = CanvasLife::default();
        press(&mut store, &life(1));
        assert_eq!(complete(&mut store, &life(1), None), Some(1));
        assert_eq!(press(&mut store, &life(1)), 1);
        // `Cut` (nhấn chỗ không đếm nhấp, mất focus cửa sổ) cắt chuỗi và trả hẹn giờ để huỷ.
        let mut store = CanvasLife::default();
        press(&mut store, &life(1));
        complete(&mut store, &life(1), Some(t));
        let cut = step(&mut store, ClickStep::Cut);
        assert_eq!(cut, [format!("cancel {t:?}")]);
        assert_eq!(press(&mut store, &life(1)), 1);
        // `Lost` của đích đang `Pressed` (mất capture) về `Idle`; của đích khác không đụng chuỗi.
        let mut store = CanvasLife::default();
        press(&mut store, &life(1));
        step(
            &mut store,
            ClickStep::Lost(&[WidgetId::root().positional_child(9)]),
        );
        assert_eq!(
            complete(&mut store, &life(1), Some(t)),
            Some(1),
            "đích khác"
        );
        let mut store = CanvasLife::default();
        press(&mut store, &life(1));
        step(&mut store, ClickStep::Lost(&[life(1).id]));
        assert_eq!(complete(&mut store, &life(1), Some(t)), None, "mất capture");
    }

    /// Mọi bước vừa huỷ hẹn giờ cũ vừa xin hẹn giờ mới phải huỷ **trước** (hẹn giờ cũ còn chiếm chỗ của ngân sách).
    #[test]
    fn a_step_cancels_the_old_timer_before_it_arms_a_new_one() {
        use crate::app::UiHost;
        let mut host = crate::testing::FakeHost::new();
        let d = std::time::Duration::from_millis(500);
        let (t1, t2) = (
            host.set_timer_after(d).expect("hẹn được"),
            host.set_timer_after(d).expect("hẹn được"),
        );
        assert_ne!(t1, t2);
        let mut store = CanvasLife::default();
        assert_eq!(press_counted(&mut store, &life(1), Some(t1)), 1);
        let mut timers = Timers::with(Some(t2));
        let count = store.click_step(ClickStep::Press(&life(1), CountOn::Press), &mut timers);
        assert_eq!(count, Some(2));
        assert_eq!(
            timers.log,
            [format!("cancel {t1:?}"), "arm true".to_owned()],
            "huỷ → tạo"
        );
        // Xin hẹn giờ thất bại: cú nhấp vẫn tính, chuỗi về `Idle`, không giữ hẹn giờ mồ côi (cũ đã huỷ, mới không có).
        let mut timers = Timers::with(None);
        let count = store.click_step(ClickStep::Press(&life(1), CountOn::Press), &mut timers);
        assert_eq!(count, Some(3));
        assert_eq!(
            timers.log,
            [format!("cancel {t2:?}"), "arm false".to_owned()]
        );
        assert_eq!(
            press_counted(&mut store, &life(1), None),
            1,
            "chuỗi đã `Idle`"
        );
    }

    #[test]
    fn a_canvas_counts_at_the_press_and_a_cancelled_press_keeps_its_chain() {
        // Hợp đồng U-CANVAS: lần nhấn đã đếm dù nhả ra ngoài.
        let t = timer();
        let mut store = CanvasLife::default();
        assert_eq!(press_counted(&mut store, &life(1), Some(t)), 1);
        step(&mut store, ClickStep::CancelPress);
        assert_eq!(
            complete(&mut store, &life(1), None),
            None,
            "nhả không đụng chuỗi"
        );
        assert_eq!(press_counted(&mut store, &life(1), Some(t)), 2);
    }

    #[test]
    fn a_cloned_store_does_not_share_writes() {
        let store = CanvasLife::default();
        store.put(&life(1), key(), red());
        let mut clone = store.clone();
        assert_eq!(
            clone.hit(&life(1), &key()),
            Some(red()),
            "clone mang theo mục"
        );
        clone.retire(&[id()]);
        clone.put(&life(1), key(), DisplayList::new());
        clone.resized(&life(1), Size::new(5.0, 5.0), 1.0);
        clone.ime_changed(&life(1), rect(1.0, 1.0, 1.0, 1.0));
        assert_eq!(
            store.hit(&life(1), &key()),
            Some(red()),
            "bản gốc giữ lệnh vẽ của nó"
        );
        assert!(
            store.resized(&life(1), Size::new(5.0, 5.0), 1.0).is_some(),
            "cỡ báo ở bản clone không thuộc bản gốc"
        );
        assert!(store.ime_changed(&life(1), rect(1.0, 1.0, 1.0, 1.0)));
        assert_eq!(clone.hit(&life(1), &key()), Some(DisplayList::new()));
    }

    #[test]
    fn retain_drops_entries_of_vanished_canvases() {
        let store = CanvasLife::default();
        let other = Life {
            id: WidgetId::root().positional_child(1),
            generation: 1,
        };
        store.resized(&life(1), Size::new(1.0, 1.0), 1.0);
        store.resized(&other, Size::new(1.0, 1.0), 1.0);
        assert_eq!(store.len(), 2);
        let keep = id();
        store.retain(|i| *i == keep);
        assert_eq!(store.len(), 1);
        assert!(store.resized(&other, Size::new(1.0, 1.0), 1.0).is_some());
    }

    #[test]
    fn cache_hit_needs_an_equal_key() {
        let store = CanvasLife::default();
        let mut first = key();
        first.paint_key = 1;
        store.put(&life(1), first.clone(), red());
        assert_eq!(store.hit(&life(1), &first), Some(red()));
        let mut other = first;
        other.pressed = true;
        assert_eq!(store.hit(&life(1), &other), None);
        let elsewhere = Life {
            id: WidgetId::root().positional_child(1),
            generation: 1,
        };
        assert_eq!(store.hit(&elsewhere, &other), None);
    }

    /// K6: thế hệ chữ nằm trong khoá, nên chỉ riêng nó khác cũng là trượt.
    #[test]
    fn cache_hit_needs_the_same_text_generation() {
        let store = CanvasLife::default();
        let mut first = key();
        first.text_generation = 7;
        store.put(&life(1), first.clone(), red());
        assert_eq!(store.hit(&life(1), &first), Some(red()));
        let mut other = first.clone();
        other.text_generation = 8;
        assert_eq!(store.hit(&life(1), &other), None);
        // Không có thứ tự: giá trị nhỏ hơn cũng là "khác".
        other.text_generation = 6;
        assert_eq!(store.hit(&life(1), &other), None);
    }

    #[test]
    fn intersect_keeps_only_a_positive_area() {
        let a = rect(0.0, 0.0, 10.0, 10.0);
        assert_eq!(
            intersect(a, rect(5.0, 5.0, 10.0, 10.0)),
            Some(rect(5.0, 5.0, 5.0, 5.0))
        );
        assert_eq!(
            intersect(a, rect(10.0, 0.0, 5.0, 5.0)),
            None,
            "chỉ chạm cạnh"
        );
        assert_eq!(intersect(a, rect(20.0, 20.0, 5.0, 5.0)), None);
    }
}
