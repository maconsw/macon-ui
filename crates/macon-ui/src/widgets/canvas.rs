//! `Canvas`: a widget for the app to draw itself (the slot for `term_view` in macon-term).
//!
//! The app passes in a **painter** `Fn(&CanvasPaint) -> DisplayList` and (optionally) an event handler
//! `Fn(CanvasEvent) -> Option<Msg>`. Canvas has no background, border or text of its own: everything visible is
//! emitted by the painter. The default layout is `Fill × Fill`.
//!
//! # Painter contract (ADR 0017 QĐ-6.1, clause H2)
//!
//! **The painter is NOT called every frame** (with a `runtime` that has `reconcile`d the tree containing the canvas:
//! `UiApp` always does; calling [`paint`](crate::paint::paint) on a runtime that has not reconciled is the error
//! `PaintError::NotReconciled`, and the painter does not run). The result of the latest call is kept (by `WidgetId`)
//! and reused as is until **at least one** row of the table below is true (compared with the last painter run of the
//! same widget):
//!
//! | # | Condition | Implementation here |
//! |---|---|---|
//! | K1 | the canvas newly appears, or is reset (kind changes at the same id, or an ancestor changes kind) | the cache is keyed by **lifetime** (id and a generation that `reconcile` assigns anew when a widget appears or is reset): `reconcile` ends the lifetime of a removed or reset id (`CanvasLife::retire`), a new lifetime cannot read the old lifetime's entry; `paint` drops entries of ids that are no longer canvases |
//! | K2 | [`Canvas::paint_key`] differs | cache key |
//! | K3 | the canvas's `rect` differs (absolute, snapped) | cache key |
//! | K4 | `scale_factor` differs | cache key |
//! | K5 | theme differs | cache key |
//! | K6 | text generation differs (the engine's `Context::text_generation`, through [`PaintInput::text_generation`](crate::paint::PaintInput::text_generation)) | cache key (`changes/U-TEXTGEN.md`) |
//! | K7 | the canvas's `focused`, `hovered` or `pressed` changes | cache key |
//! | K8 | the full path runs (oracle, test) | the cache is only an optimization: results must be equal |
//!
//! The key also has `window_focused`: the painter receives that field ([`CanvasPaint::window_focused`]) so changing
//! it must also rerun the painter. The ADR's table K1–K8 does not list this row yet (see `changes/U-CANVAS.md`). The
//! key also records the text measurement source (host or nominal): [`paint`](crate::paint::paint) called directly on
//! a `UiApp`'s runtime does not exchange paint commands with its real frames (`changes/U-CANVAS-TEXT.md`).
//!
//! These do **not** rerun the painter: a new `Callback`/painter (every `view` creates a new closure),
//! `request_redraw`, `UiCx::invalidate`, elapsed time, changed shared data (`Arc<Mutex<..>>`). The **only** way for
//! the app to force the painter to rerun is to change [`Canvas::paint_key`]. A different painter with an unchanged
//! `paint_key` is an app bug.
//!
//! Consequence: the painter is a pure function (H8). It may only read what was captured when `view` built the canvas,
//! no I/O, no clock or shared data reads. An app that reads the time in a painter (for example to blink the cursor)
//! will see the canvas "freeze".
//!
//! ## Terminal cursor blink pattern
//!
//! 1. The app keeps `cursor_on: bool` and `grid_generation: u64` in its state.
//! 2. Set a timer with `cx.set_timer_after(BLINK)`; in `on_platform_event(Timer(id))` flip `cursor_on`, call
//!    `cx.request_redraw()` and set the timer again.
//! 3. `view` emits `Canvas::new(painter).paint_key(hash(grid_generation, cursor_on))`; the painter reads `cursor_on`
//!    from the captured value (a copy in the closure), not from the clock.
//!
//! # Painting
//!
//! The painter receives an **absolute** `rect` (already snapped to physical pixels), so thousands of primitives need
//! not be translated again. The result is not copied: the output list gets a `ClipGroup` clipped to `rect` intersected
//! with the ancestors' clip region, and the group holds one `Primitive::Segment` that shares the result with the cache,
//! in the frame where the painter ran as in the frames that reuse it. Code that walks the output list reaches the
//! painter's primitives with `DisplayList::iter_flat` on the content of the group. If the rect is empty, or entirely
//! clipped away, the painter is not called.
//!
//! The painter measures text with [`CanvasPaint::text_size`] (the same measurement as labels) to centre or
//! right-align. Measuring text does not break the painter's purity: the measurement depends only on the text, text
//! style and fonts, and when fonts change the painter reruns (K6).
//!
//! # Events
//!
//! [`CanvasEvent`] coordinates are **local** (origin at the canvas's top-left corner). Events go to the handler
//! [`Canvas::on_event`], **not** to `Ui::on_platform_event`. `dispatch` (U6) picks the target by its general rules
//! (the full order is in the `//!` of `dispatch`, section "Canvas"):
//!
//! - **Pointer.** A canvas with a handler (or with a non-default [`Canvas::cursor`]) is a pointer target: it receives
//!   hover, cursor shape, `PointerMoved` and the primary button (a press gives it focus if focusable, then it holds
//!   pointer capture: dragging outside the canvas still receives `PointerMoved` and the release, with local
//!   coordinates negative or larger than the size). `PointerLeft` when hover leaves the canvas. The secondary button
//!   and `Scroll` go to the canvas with a handler under the pointer (or holding capture); if it has none they are
//!   still forwarded to the app as before. A canvas element with its own
//!   [`Element::on_context_menu`](crate::components::Element::on_context_menu) gets that message, with the point in
//!   window coordinates, instead of the secondary press and release. A canvas with a handler is an
//!   **interactive** widget (click counting, listed in `UiApp::interactive_ids` so `audit_targets` checks its hit area), even with `focusable(false)`; a
//!   canvas with only a `cursor` is not.
//! - **Keyboard.** A press, standalone text (paste, IME commit) and `Ime*` only go to the canvas that **currently has
//!   focus** and has received `FocusGained` (never before it); repeats, releases and the text accompanying a press
//!   follow that press's target (U6's physical key rule). Navigation keys (Tab, Escape, arrows, Enter,
//!   PageUp/Down, Home/End) only go to the canvas when it holds that group ([`Canvas::key_capture`]; terminal:
//!   `KeyCapture::ALL`). App-level shortcuts (`Ui::on_key`) and the focus escape chord still run first; so do
//!   the ContextMenu key and Shift+F10 when the canvas element has its own `on_context_menu`.
//! - **Handler call order.** Every handler call goes through one gate: the handler is called for **one** event, then
//!   `Ui::on_message` of the message it returns runs immediately, before the handler (of this or another canvas) is
//!   called again. A handler reading state shared with the app (`Arc<Mutex<..>>`) therefore always sees the app's
//!   reaction to every event the canvas has received before.
//! - **State transitions** (`FocusGained`, `FocusLost`, `PointerLeft`, `CaptureLost`) are emitted exactly once per
//!   change, wherever the change comes from (click, Tab, `UiCx::focus`, frame commit), and **immediately** within the
//!   event causing it, including when `on_message` changes focus (synced after every `on_message`, before the next
//!   message and before the handler is called for the current event: a mouse press focusing canvas A whose
//!   `on_message` for `FocusGained` moves focus to B gives A `FocusGained`, `FocusLost`, B `FocusGained`, and
//!   **then** A receives the press). A canvas removed from the tree, or reset (kind changes, or an ancestor changes
//!   kind, even when the new frame has a canvas with the same id) while focused, hovered or holding capture receives
//!   `CaptureLost`/`PointerLeft`/`FocusLost` through **its own** handler (previous frame); a new canvas with the same
//!   id starts as a new canvas (it inherits no focus, capture, click streak, reported size or paint commands).
//!   `CaptureLost` is losing capture other than by a user release: window focus lost, canvas removed or reset,
//!   disabled or completely clipped, a new press when the previous release was lost, a system-cancelled touch
//!   (primary release after `PointerLeft` with no `PointerMoved` in between: the canvas receives `CaptureLost`
//!   **instead of** the release, so it should drop the unfinished action there).
//! - **`WindowFocus`** goes to the focused canvas when the window's focus changes (after `CaptureLost` if capture is
//!   lost at the same time).
//! - **`Resized`** after each frame build or relayout (reported **after** that frame has been painted, before the next
//!   one) where the size given by layout (or `scale_factor`) differs from the last report (the same physical pixel
//!   count and the same `scale_factor` do not count as different), including the first time and including when the
//!   canvas has just been reset (kind changes, or an ancestor changes kind: the canvas counts as new). A
//!   `scale_factor` from the host that is not finite or not positive is discarded by `UiApp` (the old scale is kept)
//!   so it never reaches here.
//! - **Attaching a handler midway.** Only what has reached the handler counts as "reported". A `focusable(true)`
//!   canvas without [`Canvas::on_event`] that receives focus or gets a size has no listener and nothing is recorded;
//!   the first frame in which the app attaches a handler (same canvas, not reset) reports the current state:
//!   `Resized` with the size at that moment and `FocusGained` if focused, before any key. Removing the handler and
//!   attaching it again reports only what changed while removed (a different size, focus regained); state-loss
//!   notifications happening while there is no handler are received by no one.
//! - **IME.** When the canvas has focus and has a [`Canvas::ime_cursor_area`], the UI converts the area to absolute
//!   coordinates and reports it to the host when the **canvas's** area changes (or the canvas has just received
//!   focus), and only if it differs from the area **last actually sent to the host**. That last area is a single
//!   state shared with `UiCx::set_ime_cursor_area`: the app reports A, the canvas reports B, the app reports A again,
//!   then the host gets A (the canvas does not take B back until its area changes or it receives focus again); losing
//!   and regaining focus while the host still holds exactly the canvas's area does not report it again. A focused
//!   canvas that drops `ime_cursor_area` (even for one frame) has its area forgotten: declaring the same area again
//!   after the app has set another one still reaches the host.

use std::sync::Arc;

use crate::components::{Element, ElementKind};
use crate::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, SegmentKey, SegmentPrimitive,
};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::Modifiers;
use crate::engine::platform::PlatformEvent;
use crate::layouts::{FixedAdvanceMeasure, TextMeasure};
use crate::painter::{NodeCtx, PaintEnv, PaintError, Painter};
use crate::retained::SegmentRole;
use crate::runtime::UiRuntime;
use crate::widget_state::canvas::CacheKey;

pub(crate) use crate::components::kinds::canvas::TextMeter;
pub use crate::components::kinds::canvas::{Canvas, CanvasEvent, CanvasPaint};

impl<Msg> Element<Msg> {
    /// Experimental: A canvas element, default layout `Fill × Fill`.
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

/// Vẽ canvas của `ctx`: lấy lệnh vẽ từ bộ nhớ đệm hoặc gọi painter, rồi đặt vào một `ClipGroup` dưới dạng một segment dùng chung
/// `Arc` với bộ nhớ đệm.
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
    let segment = runtime
        .node_id(&node.id)
        .and_then(|node| runtime.segment_key(node, SegmentRole::Node));
    let (Some(life), Some(segment)) = (runtime.life(&node.id), segment) else {
        return Err(PaintError::NotReconciled(node.id.clone()));
    };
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
            let list = Arc::new((canvas.painter.0)(&args));
            store.put(&life, key, Arc::clone(&list));
            list
        }
    };
    let mut content = DisplayList::new();
    content.push_segment(SegmentPrimitive::new(SegmentKey(segment), list));
    let group = ClipGroup::new(ClipShape::Rect(clip), content)
        .map_err(|e| PaintError::Clip(e.to_string()))?;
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
