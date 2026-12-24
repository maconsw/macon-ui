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
//! cũng phải chạy lại painter. Bảng K1–K8 của ADR chưa liệt kê hàng này (xem `changes/U-CANVAS.md`). Khoá cũng ghi
//! nguồn đo chữ (host hay danh nghĩa): [`paint`](crate::paint::paint) gọi trực tiếp trên runtime của một `UiApp` không
//! trao đổi lệnh vẽ với khung thật của nó (`changes/U-CANVAS-TEXT.md`).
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
//! Painter đo chữ bằng [`CanvasPaint::text_size`] (cùng số đo với nhãn) để căn giữa hay căn phải. Đo chữ không phá tính
//! thuần của painter: số đo chỉ phụ thuộc chữ, kiểu chữ và font, mà font đổi thì painter chạy lại (K6).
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
//!   khi lần nhả trước bị mất, lần chạm bị hệ thống huỷ (nhả nút chính sau `PointerLeft` mà không có `PointerMoved` ở
//!   giữa: canvas nhận `CaptureLost` **thay cho** lần nhả, nên bỏ thao tác dở ở đó).
//! - **`WindowFocus`** tới canvas đang có focus khi cửa sổ đổi focus (sau `CaptureLost` nếu cùng lúc mất capture).
//! - **`Resized`** sau mỗi lần dựng khung hay layout lại (báo **sau** khi khung đó đã được vẽ, trước khung kế) mà cỡ do layout cấp
//!   (hoặc `scale_factor`) khác lần đã báo (cùng số pixel vật lý và cùng `scale_factor` thì không tính là khác), kể cả lần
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

use crate::components::{Element, ElementKind};
use crate::engine::display_list::{ClipGroup, ClipShape};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::Modifiers;
use crate::engine::platform::PlatformEvent;
use crate::layouts::{FixedAdvanceMeasure, TextMeasure};
use crate::painter::{NodeCtx, PaintEnv, PaintError, Painter};
use crate::runtime::UiRuntime;
use crate::widget_state::canvas::CacheKey;

pub(crate) use crate::components::kinds::canvas::TextMeter;
pub use crate::components::kinds::canvas::{Canvas, CanvasEvent, CanvasPaint};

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

/// Bản đo danh nghĩa cho lượt vẽ không có host (`paint::paint`), như chữ của hàng danh sách khi đó.
pub(crate) const NOMINAL_METER: TextMeter<'static> = TextMeter {
    measure: &|text, style| FixedAdvanceMeasure::default().measure(text, style),
    nominal: true,
};

/// Vẽ canvas của `ctx`: lấy lệnh vẽ từ bộ nhớ đệm hoặc gọi painter, rồi đặt vào một `ClipGroup`.
///
/// Gọi sau khi `paint` đã kiểm rect có diện tích và không bị clip hết; hàm này kiểm lại phần giao để chắc chắn
/// không gọi painter cho vùng rỗng.
///
/// Tiền điều kiện: `runtime` đã `reconcile` cây có canvas này; nếu không, trả [`PaintError::NotReconciled`] và không
/// gọi painter (không có đời thì không có bộ nhớ đệm, painter sẽ chạy mỗi lần vẽ).
///
/// Của `meter`, chỉ nguồn đo (`nominal`) vào khoá bộ nhớ đệm: `text_generation` đã đại diện cho font của host.
pub(crate) fn paint<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    canvas: &Canvas<Msg>,
    env: &PaintEnv<'_>,
    runtime: &UiRuntime,
    meter: TextMeter<'_>,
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
        nominal_text: meter.nominal,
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
                meter,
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
    use crate::engine::display_list::DisplayList;
    use crate::engine::input::{ButtonState, Key, PointerButton, ScrollDelta};
    use crate::id::WidgetId;
    use crate::widget_state::canvas::{CanvasLife, Life};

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
