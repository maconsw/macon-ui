//! `Canvas`: widget để app tự vẽ (chỗ cắm của `term_view` ở macon-term).
//!
//! App đưa vào một **painter** `Fn(&CanvasPaint) -> DisplayList` và (tuỳ chọn) một bộ nhận sự kiện
//! `Fn(CanvasEvent) -> Option<Msg>`. Canvas không có nền, viền hay chữ của riêng nó: mọi thứ nhìn thấy do
//! painter phát ra. Layout mặc định là `Fill × Fill`.
//!
//! # Hợp đồng của painter (ADR 0017 QĐ-6.1, điều khoản H2)
//!
//! **Painter KHÔNG được gọi mỗi khung.** Kết quả của lần gọi gần nhất được giữ (theo `WidgetId`) và dùng lại
//! nguyên cho tới khi **ít nhất một** hàng của bảng dưới đây đúng (so với lần painter chạy gần nhất của cùng
//! widget):
//!
//! | # | Điều kiện | Cài đặt ở đây |
//! |---|---|---|
//! | K1 | canvas mới xuất hiện, hoặc bị reset (đổi loại tại cùng id, hoặc có tổ tiên đổi loại) | mục bộ nhớ đệm của id đó không còn: `reconcile` bỏ lệnh vẽ của id bị gỡ hoặc đặt lại, `paint` bỏ mục của id không còn là canvas |
//! | K2 | [`Canvas::paint_key`] khác | khoá bộ nhớ đệm |
//! | K3 | `rect` của canvas khác (tuyệt đối, đã snap) | khoá bộ nhớ đệm |
//! | K4 | `scale_factor` khác | khoá bộ nhớ đệm |
//! | K5 | theme khác | khoá bộ nhớ đệm |
//! | K6 | thế hệ chữ khác | **chưa có nguồn**: engine ghim `ca8b31a` chưa có `text_generation` |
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
//! - **Bàn phím.** Lần nhấn, văn bản độc lập (dán, IME chốt chữ) và `Ime*` chỉ tới canvas **đang có focus**;
//!   lần lặp, lần nhả và chữ đi kèm một lần nhấn đi theo đích của lần nhấn đó (quy tắc phím vật lý của U6).
//!   Phím điều hướng (Tab, Escape, mũi tên, Enter, PageUp/Down, Home/End) chỉ tới canvas khi nó giữ nhóm đó
//!   ([`Canvas::key_capture`]; terminal: `KeyCapture::ALL`). Phím tắt cấp app (`Ui::on_key`) và hợp phím thoát
//!   focus vẫn chạy trước.
//! - **Chuyển trạng thái** (`FocusGained`, `FocusLost`, `PointerLeft`, `CaptureLost`) được phát đúng một lần mỗi
//!   lần đổi, dù đổi ở đâu (nhấp, Tab, `UiCx::focus`, chốt khung); canvas bị gỡ khỏi cây khi đang focus hoặc giữ
//!   capture vẫn nhận `FocusLost`/`CaptureLost` (bộ nhận của khung trước). `CaptureLost` là mất capture không do
//!   người dùng nhả: mất focus cửa sổ, canvas bị gỡ, vô hiệu hoặc bị cắt hoàn toàn, lần nhấn mới khi lần nhả
//!   trước bị mất.
//! - **`WindowFocus`** tới canvas đang có focus khi cửa sổ đổi focus (sau `CaptureLost` nếu cùng lúc mất capture).
//! - **`Resized`** sau mỗi lần dựng khung mà cỡ do layout cấp (hoặc `scale_factor`) khác lần đã báo, kể cả lần
//!   đầu và kể cả khi canvas vừa bị đặt lại (đổi loại, hoặc có tổ tiên đổi loại: canvas coi như mới). `scale_factor`
//!   không hữu hạn hoặc không dương từ host bị `UiApp` bỏ (giữ tỉ lệ cũ) nên không bao giờ tới đây.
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
use crate::id::WidgetId;
use crate::paint::{NodeCtx, PaintError, PaintInput, Painter};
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

/// Khoá bộ nhớ đệm: mọi đầu vào của painter (K2, K3, K4, K5, K7 và `window_focused`).
#[derive(Debug, Clone, PartialEq)]
struct CacheKey {
    paint_key: u64,
    rect: Rect,
    scale_factor: f32,
    theme: Theme,
    focused: bool,
    hovered: bool,
    pressed: bool,
    window_focused: bool,
}

/// Dữ liệu giữ theo từng canvas.
#[derive(Debug, Clone, Default)]
struct Slot {
    /// Lệnh vẽ của lần painter chạy gần nhất, kèm khoá của lần đó. `Arc` (bất biến) để clone bảng khi clone runtime
    /// không sao chép primitive; ghi mới luôn thay cả `Arc`, không sửa danh sách đang dùng chung.
    cached: Option<(CacheKey, Arc<DisplayList>)>,
    /// Cỡ và scale của lần `Resized` gần nhất đã phát.
    last_size: Option<(Size, f32)>,
    /// Vùng IME (tuyệt đối) mà canvas muốn báo ở lần gần nhất: để biết vùng **của chính nó** có đổi không. Vùng
    /// host thực sự đang giữ nằm ở `InputState::ime_area`, chung với `UiCx`.
    last_ime: Option<Rect>,
}

/// Bộ nhớ theo `WidgetId` của các canvas: bộ nhớ đệm lệnh vẽ (K1–K8), cỡ đã báo và vùng IME canvas đã muốn báo.
///
/// Nằm trong `UiRuntime` dưới `Mutex` vì `paint` chỉ nhận `&UiRuntime`. Mỗi bản runtime **sở hữu** bảng của nó
/// (vòng đời L6 ở `changes/U-CANVAS.md`): `Clone` sao chép bảng (lệnh vẽ nằm trong `Arc` bất biến nên không sao chép
/// primitive), nên ghi ở một bản (bỏ lệnh vẽ khi `reconcile`, lệnh vẽ mới, cỡ, IME) không bao giờ thấy ở bản kia.
/// Dùng chung bảng giữa các bản clone là sai: khoá chỉ gồm id và đầu vào của painter, nên bản này có thể lấy lệnh vẽ
/// của painter mà chỉ bản kia có (Codex canvas-r2). Khoá không bao giờ được giữ khi gọi mã của app.
#[derive(Debug, Default)]
pub(crate) struct CanvasStore(Mutex<HashMap<WidgetId, Slot>>);

impl Clone for CanvasStore {
    fn clone(&self) -> Self {
        Self(Mutex::new(self.slots().clone()))
    }
}

impl CanvasStore {
    fn slots(&self) -> MutexGuard<'_, HashMap<WidgetId, Slot>> {
        // Chỉ chứa dữ liệu thuần; khoá bị đầu độc (một luồng khác panic) vẫn dùng được.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Lệnh vẽ đã giữ nếu khoá khớp (clone).
    fn hit(&self, id: &WidgetId, key: &CacheKey) -> Option<DisplayList> {
        let slots = self.slots();
        match slots.get(id)?.cached.as_ref() {
            Some((cached, list)) if cached == key => Some(DisplayList::clone(list)),
            _ => None,
        }
    }

    fn put(&self, id: &WidgetId, key: CacheKey, list: DisplayList) {
        self.slots().entry(id.clone()).or_default().cached = Some((key, Arc::new(list)));
    }

    /// Giữ lại các canvas mà `keep` trả `true`; mục còn lại (widget biến mất hoặc đổi loại: K1) bị bỏ.
    pub(crate) fn retain(&self, keep: impl Fn(&WidgetId) -> bool) {
        self.slots().retain(|id, _| keep(id));
    }

    /// Bỏ **chỉ** lệnh vẽ đã giữ của các id này (K1: canvas bị đặt lại hoặc biến mất). Bộ nhớ đệm chỉ là tối ưu nên
    /// bỏ lúc nào cũng an toàn: `UiRuntime::reconcile` gọi ngay khi biết id nào bị đặt lại, kể cả khi người gọi
    /// không đi qua `UiApp`.
    pub(crate) fn drop_cached(&self, ids: &[WidgetId]) {
        let mut slots = self.slots();
        for id in ids {
            if let Some(slot) = slots.get_mut(id) {
                slot.cached = None;
            }
        }
    }

    /// Quên toàn bộ mục của các id này, kể cả cỡ đã báo: canvas bị đặt lại (đổi loại, hoặc có tổ tiên đổi loại) hay
    /// biến mất được coi là canvas mới, nên nhận lại `Resized` ở khung kế tiếp. Chỉ gọi khi khung mới đã chốt
    /// (`rebuild`), vì cỡ đã báo là state chứ không phải bộ nhớ đệm.
    pub(crate) fn forget(&self, ids: &[WidgetId]) {
        let mut slots = self.slots();
        for id in ids {
            slots.remove(id);
        }
    }

    /// Số canvas đang có mục.
    #[cfg(test)]
    fn len(&self) -> usize {
        self.slots().len()
    }

    /// Cỡ do layout cấp cho canvas `id`: trả `Resized` nếu khác lần đã phát (lần đầu cũng phát).
    pub(crate) fn resized(
        &self,
        id: &WidgetId,
        size: Size,
        scale_factor: f32,
    ) -> Option<CanvasEvent> {
        let mut slots = self.slots();
        let slot = slots.entry(id.clone()).or_default();
        if slot
            .last_size
            .is_some_and(|last| same_bits(last, (size, scale_factor)))
        {
            return None;
        }
        slot.last_size = Some((size, scale_factor));
        Some(CanvasEvent::Resized { size, scale_factor })
    }

    /// Ghi nhận vùng IME tuyệt đối mà canvas `id` muốn báo; `true` nếu khác lần trước (canvas đổi ý, hoặc lần
    /// đầu/sau [`CanvasStore::ime_forget`]) nên cần thử báo host. Việc gửi và việc "host đang giữ gì" là của
    /// `dispatch::report_ime_area` (trạng thái chung với app), không phải của store. Host từ chối thì gọi
    /// [`CanvasStore::ime_forget`] để lần sau thử lại.
    pub(crate) fn ime_changed(&self, id: &WidgetId, area: Rect) -> bool {
        let mut slots = self.slots();
        let slot = slots.entry(id.clone()).or_default();
        if slot.last_ime == Some(area) {
            return false;
        }
        slot.last_ime = Some(area);
        true
    }

    /// Quên vùng IME canvas đã muốn báo (host từ chối, hoặc canvas mất focus): lần focus sau xét lại với vùng host
    /// đang giữ lúc đó, nên bên khác đã đặt vùng khác thì canvas đặt lại.
    pub(crate) fn ime_forget(&self, id: &WidgetId) {
        if let Some(slot) = self.slots().get_mut(id) {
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
pub(crate) fn paint<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    canvas: &Canvas<Msg>,
    input: &PaintInput<'_>,
    store: &CanvasStore,
) -> Result<(), PaintError> {
    let node = ctx.node;
    let rect = node.rect;
    let Some(clip) = node.clip.map_or(Some(rect), |clip| intersect(rect, clip)) else {
        return Ok(());
    };
    let key = CacheKey {
        paint_key: canvas.paint_key,
        rect,
        scale_factor: input.scale_factor,
        theme: *input.theme,
        focused: input.focused == Some(&node.id),
        hovered: ctx.hovered,
        pressed: ctx.pressed,
        window_focused: input.window_focused,
    };
    let list = match store.hit(&node.id, &key) {
        Some(list) => list,
        None => {
            let args = CanvasPaint {
                rect,
                scale_factor: key.scale_factor,
                theme: input.theme,
                focused: key.focused,
                hovered: key.hovered,
                window_focused: key.window_focused,
            };
            let list = (canvas.painter.0)(&args);
            store.put(&node.id, key, list.clone());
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
    /// Canvas đang có focus. Với phím, chữ và IME, `dispatch` đặt `true` cho đích nó đã chọn (lần nhả đi theo
    /// lần nhấn dù focus đã đổi).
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
/// `TextInput`, `Ime*` và `FocusChanged` chỉ tới canvas đang có focus; sự kiện không liên quan tới canvas
/// (và sự kiện chuyển trạng thái do dispatch sinh: `PointerLeft`, `FocusGained`, `FocusLost`, `CaptureLost`,
/// `Resized`) không do hàm này tạo ra.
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

/// Sự kiện canvas khi cửa sổ nhận hoặc mất focus: `CaptureLost` (nếu canvas đang giữ capture và cửa sổ mất
/// focus), rồi `WindowFocus` (nếu canvas đang có focus). Theo thứ tự đó.
pub(crate) fn window_focus_events(
    window_focused: bool,
    canvas_focused: bool,
    canvas_captured: bool,
) -> Vec<CanvasEvent> {
    let mut out = Vec::new();
    if !window_focused && canvas_captured {
        out.push(CanvasEvent::CaptureLost);
    }
    if canvas_focused {
        out.push(CanvasEvent::WindowFocus(window_focused));
    }
    out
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
    fn window_focus_loss_cancels_capture_then_reports_focus() {
        assert_eq!(
            window_focus_events(false, true, true),
            [CanvasEvent::CaptureLost, CanvasEvent::WindowFocus(false)]
        );
        assert_eq!(
            window_focus_events(false, false, true),
            [CanvasEvent::CaptureLost]
        );
        assert_eq!(
            window_focus_events(true, true, true),
            [CanvasEvent::WindowFocus(true)],
            "lấy lại focus cửa sổ không phải mất capture"
        );
        assert!(window_focus_events(false, false, false).is_empty());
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

    #[test]
    fn resized_is_reported_once_per_change() {
        let store = CanvasStore::default();
        let size = Size::new(80.0, 24.0);
        assert_eq!(
            store.resized(&id(), size, 1.0),
            Some(CanvasEvent::Resized {
                size,
                scale_factor: 1.0
            }),
            "lần đầu thấy canvas"
        );
        assert_eq!(store.resized(&id(), size, 1.0), None, "cùng cỡ");
        assert!(store.resized(&id(), Size::new(81.0, 24.0), 1.0).is_some());
        assert!(
            store.resized(&id(), Size::new(81.0, 24.0), 1.5).is_some(),
            "đổi scale cũng là đổi"
        );
        let other = WidgetId::root().positional_child(1);
        assert!(store.resized(&other, size, 1.0).is_some(), "theo từng id");
    }

    #[test]
    fn resized_compares_bits_so_a_nan_is_reported_once() {
        let store = CanvasStore::default();
        let size = Size::new(80.0, 24.0);
        assert!(store.resized(&id(), size, f32::NAN).is_some());
        assert_eq!(
            store.resized(&id(), size, f32::NAN),
            None,
            "NaN không phải \"luôn khác\""
        );
        let nan_size = Size::new(f32::NAN, 24.0);
        assert!(store.resized(&id(), nan_size, 1.0).is_some());
        assert_eq!(store.resized(&id(), nan_size, 1.0), None);
    }

    #[test]
    fn ime_area_is_absolute_and_the_canvas_wants_to_report_only_when_its_own_area_changes() {
        let c = ctx(true);
        let local = rect(4.0, 6.0, 1.0, 10.0);
        let abs = ime_area_absolute(c.rect, local);
        assert_eq!(abs, rect(14.0, 26.0, 1.0, 10.0));
        let store = CanvasStore::default();
        assert!(store.ime_changed(&id(), abs));
        assert!(
            !store.ime_changed(&id(), abs),
            "không đổi thì không báo lại"
        );
        assert!(store.ime_changed(&id(), rect(15.0, 26.0, 1.0, 10.0)));
        store.ime_forget(&id());
        assert!(
            store.ime_changed(&id(), rect(15.0, 26.0, 1.0, 10.0)),
            "đã quên (host từ chối hoặc mất focus) thì xét lại"
        );
    }

    #[test]
    fn drop_cached_keeps_the_reported_size_but_forget_drops_the_whole_entry() {
        let store = CanvasStore::default();
        let theme = Theme::light();
        let key = CacheKey {
            paint_key: 0,
            rect: rect(0.0, 0.0, 10.0, 10.0),
            scale_factor: 1.0,
            theme,
            focused: false,
            hovered: false,
            pressed: false,
            window_focused: true,
        };
        let size = Size::new(10.0, 10.0);
        store.put(&id(), key.clone(), DisplayList::new());
        store.resized(&id(), size, 1.0);
        store.drop_cached(&[id()]);
        assert_eq!(store.hit(&id(), &key), None, "lệnh vẽ bỏ");
        assert_eq!(store.resized(&id(), size, 1.0), None, "cỡ đã báo còn");
        store.put(&id(), key.clone(), DisplayList::new());
        store.forget(&[id()]);
        assert_eq!(store.hit(&id(), &key), None);
        assert!(store.resized(&id(), size, 1.0).is_some(), "như canvas mới");
        store.forget(&[WidgetId::root().positional_child(9)]); // id lạ: không sao
    }

    #[test]
    fn a_cloned_store_does_not_share_writes() {
        let store = CanvasStore::default();
        let key = CacheKey {
            paint_key: 0,
            rect: rect(0.0, 0.0, 10.0, 10.0),
            scale_factor: 1.0,
            theme: Theme::light(),
            focused: false,
            hovered: false,
            pressed: false,
            window_focused: true,
        };
        let mut red = DisplayList::new();
        red.push_rect(RectPrimitive::new(
            rect(0.0, 0.0, 1.0, 1.0),
            Color::new(1.0, 0.0, 0.0, 1.0),
        ));
        store.put(&id(), key.clone(), red.clone());
        let clone = store.clone();
        assert_eq!(
            clone.hit(&id(), &key),
            Some(red.clone()),
            "clone mang theo mục"
        );
        clone.drop_cached(&[id()]);
        clone.put(&id(), key.clone(), DisplayList::new());
        clone.resized(&id(), Size::new(5.0, 5.0), 1.0);
        clone.ime_changed(&id(), rect(1.0, 1.0, 1.0, 1.0));
        assert_eq!(
            store.hit(&id(), &key),
            Some(red),
            "bản gốc giữ lệnh vẽ của nó"
        );
        assert!(
            store.resized(&id(), Size::new(5.0, 5.0), 1.0).is_some(),
            "cỡ báo ở bản clone không thuộc bản gốc"
        );
        assert!(store.ime_changed(&id(), rect(1.0, 1.0, 1.0, 1.0)));
        assert_eq!(clone.hit(&id(), &key), Some(DisplayList::new()));
    }

    #[test]
    fn retain_drops_entries_of_vanished_canvases() {
        let store = CanvasStore::default();
        let other = WidgetId::root().positional_child(1);
        store.resized(&id(), Size::new(1.0, 1.0), 1.0);
        store.resized(&other, Size::new(1.0, 1.0), 1.0);
        assert_eq!(store.len(), 2);
        let keep = id();
        store.retain(|i| *i == keep);
        assert_eq!(store.len(), 1);
        assert!(store.resized(&other, Size::new(1.0, 1.0), 1.0).is_some());
    }

    #[test]
    fn cache_hit_needs_an_equal_key() {
        let store = CanvasStore::default();
        let theme = Theme::light();
        let key = CacheKey {
            paint_key: 1,
            rect: rect(0.0, 0.0, 10.0, 10.0),
            scale_factor: 1.0,
            theme,
            focused: false,
            hovered: false,
            pressed: false,
            window_focused: true,
        };
        let mut list = DisplayList::new();
        list.push_rect(RectPrimitive::new(
            rect(0.0, 0.0, 1.0, 1.0),
            Color::new(1.0, 0.0, 0.0, 1.0),
        ));
        store.put(&id(), key.clone(), list.clone());
        assert_eq!(store.hit(&id(), &key), Some(list));
        let mut other = key;
        other.pressed = true;
        assert_eq!(store.hit(&id(), &other), None);
        assert_eq!(
            store.hit(&WidgetId::root().positional_child(1), &other),
            None
        );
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
