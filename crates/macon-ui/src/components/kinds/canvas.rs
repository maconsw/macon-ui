//! [`Canvas`], [`CanvasPaint`], [`CanvasEvent`]: mô tả của canvas, đầu vào của painter và sự kiện tới bộ nhận. [`Canvas`] là
//! dữ liệu của `ElementKind::Canvas`. Đường dẫn công khai là `macon_ui::widgets::canvas::..`; hợp đồng của painter và đường
//! đi của sự kiện ở tài liệu module đó.

use std::fmt;
use std::sync::Arc;

use crate::callback::Callback;
use crate::components::KeyCapture;
use crate::engine::display_list::DisplayList;
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{ButtonState, CursorIcon, Key, Modifiers, PointerButton, ScrollDelta};
use crate::engine::text::TextStyle;
use crate::layout_types::sane;
use crate::themes::Theme;

/// Experimental: Đầu vào của painter. Chỉ đọc; xem hợp đồng "painter không được gọi mỗi khung" ở tài liệu
/// module [`canvas`](crate::widgets::canvas).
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
    /// Bản đo chữ của [`CanvasPaint::text_size`].
    pub(crate) meter: TextMeter<'a>,
}

impl CanvasPaint<'_> {
    /// Experimental: Bề rộng và chiều cao (dp) của `text` khi dàn theo `style`, để căn giữa hay căn phải chữ mà painter
    /// sắp vẽ bằng một `TextPrimitive` cùng `text` và `style`:
    ///
    /// ```
    /// use macon_ui::components::TextRole;
    /// use macon_ui::engine::display_list::{DisplayList, TextPrimitive};
    /// use macon_ui::engine::geometry::Point;
    /// use macon_ui::widgets::canvas::Canvas;
    ///
    /// let canvas = Canvas::<()>::new(|p| {
    ///     let style = p.theme.typography.style_for(TextRole::Body);
    ///     let size = p.text_size("42 %", &style);
    ///     let origin = Point::new(
    ///         p.rect.origin.x + (p.rect.size.width - size.width) / 2.0,
    ///         p.rect.origin.y + (p.rect.size.height - size.height) / 2.0,
    ///     );
    ///     let mut list = DisplayList::new();
    ///     list.push_text(TextPrimitive::new(origin, "42 %", p.theme.colors.on_surface, style));
    ///     list
    /// });
    /// ```
    ///
    /// - Cùng bản đo với layout của nhãn ([`UiHost::measure_text`](crate::app::UiHost::measure_text) của host), nên cùng chữ
    ///   và kiểu chữ thì cùng số đo. `style.max_width` có tác dụng (chữ xuống dòng). Kết quả chưa snap vào pixel vật lý.
    /// - Số đo không hợp lệ của host được làm sạch như của nhãn: NaN, vô cực và số âm thành 0, số quá lớn bị kẹp.
    /// - Mỗi lời gọi là một lần đo, và chỉ khi painter chạy: khung dùng lại lệnh vẽ cũ không đo gì. Font đổi thì painter
    ///   chạy lại (hàng K6 ở tài liệu module [`canvas`](crate::widgets::canvas)) nên số đo không bị cũ.
    /// - Gọi [`paint`](crate::paint::paint) trực tiếp thì không có host: số đo là danh nghĩa
    ///   ([`FixedAdvanceMeasure`](crate::layouts::FixedAdvanceMeasure) mặc định).
    pub fn text_size(&self, text: &str, style: &TextStyle) -> Size {
        let size = (self.meter.measure)(text, style);
        Size::new(sane(size.width), sane(size.height))
    }
}

/// Bản đo chữ mà một lượt vẽ cho painter của canvas mượn (chưa làm sạch số đo). Là `Fn` chứ không phải `&mut dyn
/// TextMeasure` vì painter chỉ có `&CanvasPaint`; `CanvasPaint` nhờ vậy vẫn `Copy` và hiệp biến theo `'a`.
#[derive(Clone, Copy)]
pub(crate) struct TextMeter<'a> {
    pub(crate) measure: &'a dyn Fn(&str, &TextStyle) -> Size,
    /// Số đo danh nghĩa (lượt vẽ không có host), không phải của host. Vào khoá bộ nhớ đệm lệnh vẽ của canvas.
    pub(crate) nominal: bool,
}

impl fmt::Debug for TextMeter<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("TextMeter(..)")
    }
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
pub(crate) struct PaintFn(
    pub(crate) Arc<dyn for<'a> Fn(&CanvasPaint<'a>) -> DisplayList + Send + Sync>,
);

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
/// [`Canvas::new`] rồi đưa vào [`Element::canvas`](crate::components::Element::canvas). Xem tài liệu module [`canvas`](crate::widgets::canvas) về hợp đồng của painter và đường đi
/// của sự kiện.
///
/// `focusable`, `key_capture` và `cursor` ở đây là mặc định **của canvas**; builder cùng tên ở cấp phần tử
/// ([`Element::focusable`](crate::components::Element::focusable), [`Element::key_capture`](crate::components::Element::key_capture), [`Element::cursor_icon`](crate::components::Element::cursor_icon)) vẫn dùng được: `focusable` và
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
    /// tài liệu module [`canvas`](crate::widgets::canvas).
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
    /// tắc ghi-sau-khi-giao của `CanvasLife`).
    pub(crate) fn listens(&self) -> bool {
        self.on_event.is_some()
    }

    /// Gọi bộ nhận sự kiện (nếu có).
    pub(crate) fn emit(&self, event: CanvasEvent) -> Option<Msg> {
        self.on_event.as_ref().and_then(|f| f.call(event))
    }
}
