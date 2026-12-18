//! Mô hình tham chiếu ngẫu nhiên của đích câu trả lời clipboard (uclip-fix2, mục 8 của `changes/U-CLIPBOARD.md`): đóng
//! lớp lỗi "câu trả lời clipboard tới sai đích" (vòng 1: `paste_target` một ô; vòng 2: ô mới cùng `WidgetId`, đổi host,
//! ranh giới sự kiện của `post`) bằng **một** mô hình, thay vì từng ví dụ.
//!
//! - **Host**: [`FakeHost`] (cổng cử chỉ và focus như engine). Câu trả lời được tính **ngay sau** sự kiện đã xin (engine
//!   áp lệnh ghi rồi đọc), rồi giữ trong hàng FIFO và giao muộn ngẫu nhiên, đúng thứ tự xin; đổi host bỏ mọi câu chưa giao.
//! - **Thao tác** (PRNG `SplitMix64`, seed cố định): Ctrl+V (có khi kèm một `post` xin đọc trước lần nhả), Ctrl+A rồi
//!   Ctrl+X, giao một câu trả lời, Tab, `post` focus/blur, `post` xin đọc ở một sự kiện host mới, gỡ/thêm ô `a` (cùng id,
//!   đời mới), đổi loại `a` (`TextInput`/`TextArea`: đặt lại, đời mới), vô hiệu một ô, đổi nội dung clipboard, host bỏ lệnh
//!   ghi (`Ignore`), app xin đọc trong `on_key` hay khi nhận câu trả lời, app đổi chữ của ô, loạt Ctrl+V làm tràn hàng
//!   (8 mục), đổi host (`UiApp::begin_rerun` và `FakeHost` mới).
//! - **Mô hình tham chiếu**: hàng các mục dự kiến (đích là **đời** ô chụp lúc xin) và số câu phải bỏ, độc lập với
//!   `ClipboardWaits`. Kiểm sau **mỗi** thao tác:
//!   1. văn bản dán chỉ vào ô đúng đời đã xin, còn focus và không vô hiệu, đúng bằng câu trả lời thay vùng chọn; ô khác
//!      không đổi;
//!   2. cắt chỉ xoá khi đọc lại khớp chuỗi đã ghi, cùng đời, qua cổng, vùng chọn chưa đổi;
//!   3. chữ không đổi ngoài các trường hợp trên và lần app tự đổi chữ (không mất chữ khi không xác nhận);
//!   4. đổi host: hàng của UI rỗng, không còn câu phải bỏ; các câu sau đi đúng mục mới (điều 1, 2, 5);
//!   5. hàng của UI không quá 8 mục và bằng hàng của mô hình (số mục, số câu phải bỏ); câu tới app đúng bằng câu của mục có
//!      app xin (hay khi không ai xin).

use std::collections::VecDeque;
use std::ops::Range;

use super::{UiApp, UiCx};
use crate::components::Element;
use crate::engine::clipboard::ClipboardError;
use crate::engine::geometry::{Point, Size};
use crate::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton};
use crate::engine::platform::PlatformEvent;
use crate::id::WidgetId;
use crate::layouts::Length;
use crate::runtime::{EventFlow, KeyPress, Ui};
use crate::testing::{FakeClipboardWrite, FakeHost};
use crate::text_edit::TextEditState;
use crate::widget_state::canvas::Life;
use crate::widgets::text_area::TextArea;
use crate::widgets::text_input::TextInput;

/// Số chuỗi thao tác và số bước mỗi chuỗi.
const SEQUENCES: u64 = 2_000;
const STEPS: usize = 40;
/// Seed gốc; chuỗi `k` dùng seed `SEED + k * 0x9E37_79B9_7F4A_7C15` (in ra khi lỗi).
const SEED: u64 = 0x5EED_C11B_0002;
/// Số mục tối đa của hàng chờ theo bảng trạng thái (mục 8), viết lại ở đây để mô hình không đọc hằng của mã.
const MAX_WAITS: usize = 8;

/// PRNG `SplitMix64`: xác định theo seed, không thêm phụ thuộc.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Edit(usize, String),
    Ask,
    Focus(usize),
    Blur,
}

/// Hai ô: `a` (có thể bị gỡ, hay đổi loại) và `b`.
struct App {
    texts: [String; 2],
    a_gone: bool,
    a_area: bool,
    disabled: [bool; 2],
    ask_on_key: bool,
    ask_on_answer: bool,
    /// Mọi `ClipboardText` tới `on_platform_event`, theo thứ tự.
    answers: Vec<Result<String, ClipboardError>>,
}

fn field(i: usize) -> WidgetId {
    WidgetId::from_keys(["main", ["a", "b"][i]])
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Edit(i, text) = msg {
            self.texts[i] = text;
        }
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Ask => cx.request_clipboard_text(),
            Msg::Focus(i) => {
                let _ = cx.focus(&field(i));
            }
            Msg::Blur => cx.blur(),
            other => self.update(other),
        }
    }

    fn on_key(&mut self, _key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if self.ask_on_key {
            cx.request_clipboard_text();
        }
        EventFlow::Continue
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if let PlatformEvent::ClipboardText(answer) = event {
            self.answers.push(answer.clone());
            if self.ask_on_answer {
                cx.request_clipboard_text();
            }
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<Msg> {
        let mut fields = Vec::new();
        if !self.a_gone {
            let a = if self.a_area {
                Element::text_area(TextArea::new(self.texts[0].clone(), |s| Msg::Edit(0, s)))
                    .width(Length::Fixed(200.0))
            } else {
                Element::text_input(TextInput::new(self.texts[0].clone(), |s| Msg::Edit(0, s)))
            };
            fields.push(a.with_key("a").disabled(self.disabled[0]));
        }
        fields.push(
            Element::text_input(TextInput::new(self.texts[1].clone(), |s| Msg::Edit(1, s)))
                .with_key("b")
                .disabled(self.disabled[1]),
        );
        Element::stack(vec![Element::column(fields).with_key("main")])
    }
}

/// Việc của ô mà mô hình dự kiến cho một mục.
#[derive(Clone)]
enum FieldExpect {
    Paste(Life),
    Cut {
        life: Life,
        written: String,
        selection: Range<usize>,
    },
}

/// Một mục dự kiến: các lần xin đọc của một sự kiện.
struct Expect {
    field: Option<FieldExpect>,
    app: bool,
}

/// Mô hình đã thực sự đi qua các trường hợp khó bao nhiêu lần (khẳng định ở cuối test).
#[derive(Debug, Default, Clone, Copy)]
struct Coverage {
    /// Câu trả lời của đời cũ của `a` tới khi đời mới của `a` đang focus.
    stale_life_focused: usize,
    /// Câu trả lời của mục đã bị đẩy khỏi hàng (bỏ).
    dropped_answers: usize,
    /// Đổi host khi còn mục chờ / khi còn câu phải bỏ.
    host_change_waiting: usize,
    host_change_dropped: usize,
    /// `post` xin đọc khi còn mục chờ.
    post_while_waiting: usize,
    /// Lần dán vào ô / lần cắt được xác nhận / lần cắt không được xác nhận.
    pastes: usize,
    cuts_confirmed: usize,
    cuts_refused: usize,
}

impl Coverage {
    fn add(&mut self, o: &Coverage) {
        self.stale_life_focused += o.stale_life_focused;
        self.dropped_answers += o.dropped_answers;
        self.host_change_waiting += o.host_change_waiting;
        self.host_change_dropped += o.host_change_dropped;
        self.post_while_waiting += o.post_while_waiting;
        self.pastes += o.pastes;
        self.cuts_confirmed += o.cuts_confirmed;
        self.cuts_refused += o.cuts_refused;
    }
}

/// `Modifiers` chỉ có Ctrl (không dựng bằng literal: struct có thể mở rộng ở engine).
#[allow(clippy::field_reassign_with_default)]
fn ctrl() -> Modifiers {
    let mut m = Modifiers::default();
    m.ctrl = true;
    m
}

fn letter(c: &str) -> Key {
    Key::Character(c.into())
}

struct Rig {
    app: UiApp<App>,
    host: FakeHost,
    /// Câu trả lời host đã tính mà chưa giao, theo thứ tự xin.
    held: VecDeque<Result<String, ClipboardError>>,
    /// Hàng của mô hình và số câu phải bỏ.
    waits: VecDeque<Expect>,
    dropped: usize,
    /// Các thao tác đã chạy (in khi lỗi).
    log: Vec<&'static str>,
    cover: Coverage,
}

impl Rig {
    fn new() -> Self {
        let mut rig = Self {
            app: UiApp::new(App {
                texts: ["ab".to_owned(), "cd".to_owned()],
                a_gone: false,
                a_area: false,
                disabled: [false; 2],
                ask_on_key: false,
                ask_on_answer: false,
                answers: Vec::new(),
            })
            .with_draw(false),
            host: FakeHost::new(),
            held: VecDeque::new(),
            waits: VecDeque::new(),
            dropped: 0,
            log: Vec::new(),
            cover: Coverage::default(),
        };
        rig.host.put_clipboard("xy");
        rig.start();
        rig
    }

    /// Khung đầu trên host hiện tại (như `run_scripted_app`: `Resized` rồi vẽ).
    fn start(&mut self) {
        let resized = PlatformEvent::Resized {
            size: Size::new(400.0, 300.0),
            scale_factor: 1.0,
        };
        assert!(self.handle(resized).is_none());
        assert!(self.handle(PlatformEvent::RedrawRequested).is_none());
        self.pump();
    }

    fn trail(&self) -> String {
        let from = self.log.len().saturating_sub(12);
        self.log[from..].join(" > ")
    }

    /// Một sự kiện qua `FakeHost` như engine; trả câu trả lời mà sự kiện này đã xin (tính ngay, như engine).
    fn handle(&mut self, event: PlatformEvent) -> Option<Result<String, ClipboardError>> {
        self.host.begin_event(&event);
        self.app.handle(event.clone(), &mut self.host);
        let _ = self.host.end_event(&event);
        self.host.take_clipboard_answer()
    }

    /// `post` trong một sự kiện host mới `host_event` (không qua `handle`).
    fn post(
        &mut self,
        msg: Msg,
        host_event: &PlatformEvent,
    ) -> Option<Result<String, ClipboardError>> {
        self.host.begin_event(host_event);
        self.app.post([msg], &mut self.host);
        let _ = self.host.end_event(host_event);
        self.host.take_clipboard_answer()
    }

    fn pump(&mut self) {
        for _ in 0..8 {
            if !self.host.take_redraw_request() {
                return;
            }
            assert!(self.handle(PlatformEvent::RedrawRequested).is_none());
        }
        panic!("UI xin khung liên tục");
    }

    fn rebuild(&mut self, change: impl FnOnce(&mut App)) {
        change(self.app.app_mut());
        assert!(self.handle(PlatformEvent::RedrawRequested).is_none());
        self.pump();
    }

    fn focused_field(&self) -> Option<usize> {
        let focused = self.app.runtime().focused()?;
        (0..2).find(|&i| *focused == field(i))
    }

    fn edit(&self, i: usize) -> Option<TextEditState> {
        self.app.runtime().state(&field(i))?.edit.clone()
    }

    fn life(&self, i: usize) -> Option<Life> {
        self.app.runtime().life(&field(i))
    }

    /// Ô `i` có trong cây và không vô hiệu (theo app; mọi thao tác đổi cây đều vẽ lại ngay nên khớp khung đã chốt).
    fn accepts(&self, i: usize) -> bool {
        let app = self.app.app();
        (i == 1 || !app.a_gone) && !app.disabled[i]
    }

    /// Ô đang focus và nhận phím: chỉ số của nó.
    fn typing_field(&self) -> Option<usize> {
        self.focused_field().filter(|&i| self.accepts(i))
    }

    /// Ô của đời `life` nếu đời đó còn sống, đang focus và nhận phím (cổng lúc giao của bảng trạng thái).
    fn live_focused(&self, life: &Life) -> Option<usize> {
        let i = (0..2).find(|&i| field(i) == life.id)?;
        (self.life(i).as_ref() == Some(life) && self.typing_field() == Some(i)).then_some(i)
    }

    /// Mô hình: sự kiện vừa chạy có xin đọc khi và chỉ khi ô hay app dự kiến xin; có thì thêm một mục.
    fn asked(
        &mut self,
        answer: Option<Result<String, ClipboardError>>,
        field: Option<FieldExpect>,
        app: bool,
        ctx: &str,
    ) {
        assert_eq!(
            answer.is_some(),
            field.is_some() || app,
            "{ctx}: host có lần xin đọc khác mô hình (ô {}, app {app}; focus {:?}) | {}",
            field.is_some(),
            self.app.runtime().focused(),
            self.trail()
        );
        if let Some(answer) = answer {
            self.held.push_back(answer);
            if self.waits.len() == MAX_WAITS {
                self.waits.pop_front();
                self.dropped += 1;
            }
            self.waits.push_back(Expect { field, app });
        }
    }

    fn press(&mut self, key: Key, m: Modifiers, field: Option<FieldExpect>, ctx: &str) {
        let app = self.app.app().ask_on_key;
        let answer = self.handle(PlatformEvent::key(key, ButtonState::Pressed, false, m));
        self.asked(answer, field, app, ctx);
        self.pump();
    }

    fn release(&mut self, key: Key, m: Modifiers, ctx: &str) {
        let answer = self.handle(PlatformEvent::key(key, ButtonState::Released, false, m));
        assert!(
            answer.is_none(),
            "{ctx}: lần nhả phím xin đọc | {}",
            self.trail()
        );
        self.pump();
    }

    fn ctrl_v_press(&mut self, ctx: &str) {
        let field = self
            .typing_field()
            .and_then(|i| self.life(i))
            .map(FieldExpect::Paste);
        self.press(letter("v"), ctrl(), field, ctx);
    }

    fn ctrl_v(&mut self, ctx: &str) {
        self.ctrl_v_press(ctx);
        self.release(letter("v"), ctrl(), ctx);
    }

    fn ctrl_x(&mut self, ctx: &str) {
        let field = self.typing_field().and_then(|i| {
            let edit = self.edit(i)?;
            let selection = edit.selection();
            (!selection.is_empty() && edit.preedit().is_none()).then_some(())?;
            Some(FieldExpect::Cut {
                life: self.life(i)?,
                written: edit.selected_text().to_owned(),
                selection,
            })
        });
        self.press(letter("x"), ctrl(), field, ctx);
        self.release(letter("x"), ctrl(), ctx);
    }

    fn key(&mut self, key: Key, m: Modifiers, ctx: &str) {
        self.press(key.clone(), m, None, ctx);
        self.release(key, m, ctx);
    }

    /// App xin đọc trong một `post` ở một sự kiện host mới (có cử chỉ hay không).
    fn post_ask(&mut self, gesture: bool, ctx: &str) {
        let event = if gesture {
            PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state: ButtonState::Released,
                position: Point::new(1.0, 1.0),
            }
        } else {
            PlatformEvent::Woken
        };
        if !self.waits.is_empty() {
            self.cover.post_while_waiting += 1;
        }
        let answer = self.post(Msg::Ask, &event);
        self.asked(answer, None, true, ctx);
        self.pump();
    }

    fn post_quiet(&mut self, msg: Msg, ctx: &str) {
        let answer = self.post(msg, &PlatformEvent::Woken);
        assert!(
            answer.is_none(),
            "{ctx}: post không xin mà host có lần xin | {}",
            self.trail()
        );
        self.pump();
    }

    /// Đổi host: engine mới (`begin_rerun`), clipboard của hệ thống giữ nguyên, câu chưa giao của host cũ mất.
    fn change_host(&mut self) {
        if !self.waits.is_empty() {
            self.cover.host_change_waiting += 1;
        }
        if self.dropped > 0 {
            self.cover.host_change_dropped += 1;
        }
        let clipboard = self.host.clipboard().map(str::to_owned);
        self.app.begin_rerun();
        self.host = FakeHost::new();
        if let Some(text) = clipboard {
            self.host.put_clipboard(text);
        }
        self.held.clear();
        self.waits.clear();
        self.dropped = 0;
        self.start();
    }

    /// Giao câu trả lời cũ nhất mà host đang giữ, và kiểm điều 1, 2, 3, 5 với dự kiến của mô hình.
    fn deliver(&mut self, ctx: &str) {
        let Some(answer) = self.held.pop_front() else {
            return;
        };
        let (target, app) = if self.dropped > 0 {
            self.dropped -= 1;
            self.cover.dropped_answers += 1;
            (None, false)
        } else if let Some(wait) = self.waits.pop_front() {
            (wait.field, wait.app)
        } else {
            (None, true)
        };
        let mut want = self.app.app().texts.clone();
        let answers_before = self.app.app().answers.len();
        if let Some(FieldExpect::Paste(life) | FieldExpect::Cut { life, .. }) = &target
            && life.id == field(0)
            && self.life(0).is_some_and(|now| now != *life)
            && self.focused_field() == Some(0)
        {
            self.cover.stale_life_focused += 1;
        }
        match &target {
            Some(FieldExpect::Paste(life)) => {
                if let (Ok(text), Some(i)) = (&answer, self.live_focused(life)) {
                    let edit = self.edit(i).expect("ô đang focus có state soạn thảo");
                    let (old, s) = (edit.text(), edit.selection());
                    want[i] = format!("{}{}{}", &old[..s.start], text, &old[s.end..]);
                    self.cover.pastes += 1;
                }
            }
            Some(FieldExpect::Cut {
                life,
                written,
                selection,
            }) => {
                let confirmed = matches!(&answer, Ok(read) if read == written);
                let target = self.live_focused(life).filter(|&i| {
                    self.edit(i).is_some_and(|edit| {
                        edit.preedit().is_none()
                            && edit.selection() == *selection
                            && edit.selected_text() == written
                    })
                });
                match (confirmed, target) {
                    (true, Some(i)) => {
                        let edit = self.edit(i).expect("ô đang focus có state soạn thảo");
                        let old = edit.text();
                        want[i] = format!("{}{}", &old[..selection.start], &old[selection.end..]);
                        self.cover.cuts_confirmed += 1;
                    }
                    _ => self.cover.cuts_refused += 1,
                }
            }
            None => {}
        }
        let again = self.handle(PlatformEvent::ClipboardText(answer.clone()));
        assert!(
            again.is_none(),
            "{ctx}: lần xin trong lúc xử lý câu trả lời có câu trả lời | {}",
            self.trail()
        );
        self.pump();
        assert_eq!(
            self.app.app().texts,
            want,
            "{ctx}: chữ của các ô khác mô hình (điều 1, 2, 3) | {}",
            self.trail()
        );
        let got = &self.app.app().answers[answers_before..];
        if app {
            assert_eq!(
                got,
                [answer],
                "{ctx}: app không nhận đúng câu của nó | {}",
                self.trail()
            );
        } else {
            assert!(
                got.is_empty(),
                "{ctx}: câu của UI tới app: {got:?} | {}",
                self.trail()
            );
        }
    }

    /// Điều 4, 5: hàng của UI không quá 8 mục và bằng hàng của mô hình; số câu host giữ bằng số mục cộng số câu phải bỏ.
    fn check(&self, ctx: &str) {
        let waits = &self.app.clipboard;
        assert!(
            waits.queue.len() <= MAX_WAITS,
            "{ctx}: hàng quá {MAX_WAITS} mục"
        );
        assert_eq!(
            (waits.queue.len(), waits.dropped),
            (self.waits.len(), self.dropped),
            "{ctx}: hàng của UI (mục, câu phải bỏ) khác mô hình | {}",
            self.trail()
        );
        assert_eq!(
            self.held.len(),
            self.waits.len() + self.dropped,
            "{ctx}: mô hình tự lệch"
        );
    }

    /// Một thao tác ngẫu nhiên, rồi kiểm.
    fn step(&mut self, rng: &mut Rng, deliver_weight: usize, ctx: &str) {
        let before = self.app.app().texts.clone();
        let mut want = Some(before.clone());
        let op = rng.below(17 + deliver_weight);
        let name = match op {
            0 | 1 => "ctrl+v",
            2 => "ctrl+a ctrl+x",
            3 => "tab",
            4 => "focus/blur",
            5 => "post xin",
            6 => "gỡ/thêm a",
            7 => "đổi loại a",
            8 => "vô hiệu",
            9 => "clipboard",
            10 => "ghi Ignore/Store",
            11 => "đổi host",
            12 => "app xin ở on_key",
            13 => "app xin khi nhận",
            14 => "app đổi chữ",
            15 => "loạt ctrl+v",
            16 => "ctrl+v rồi post xin",
            _ => "giao",
        };
        self.log.push(name);
        let ctx = format!("{ctx} [{name}]");
        match op {
            0 | 1 => self.ctrl_v(&ctx),
            2 => {
                self.key(letter("a"), ctrl(), &ctx);
                self.ctrl_x(&ctx);
            }
            3 => self.key(Key::Named(NamedKey::Tab), Modifiers::default(), &ctx),
            4 => {
                let msg = match rng.below(3) {
                    2 => Msg::Blur,
                    i => Msg::Focus(i),
                };
                self.post_quiet(msg, &ctx);
            }
            5 => self.post_ask(rng.chance(50), &ctx),
            6 => self.rebuild(|a| a.a_gone = !a.a_gone),
            7 => self.rebuild(|a| a.a_area = !a.a_area),
            8 => {
                let i = rng.below(2);
                self.rebuild(|a| a.disabled[i] = !a.disabled[i]);
            }
            9 => {
                let text = rng.pick(&["xy", "ab", "abc", "cd", "q", "", "TEXT"]);
                let text = match text {
                    "TEXT" => before[rng.below(2)].clone(),
                    other => other.to_owned(),
                };
                self.host.put_clipboard(text);
            }
            10 => self.host.set_clipboard_write(if rng.chance(30) {
                FakeClipboardWrite::Ignore
            } else {
                FakeClipboardWrite::Store
            }),
            11 => {
                if rng.chance(40) {
                    self.change_host();
                }
            }
            12 => {
                let on = rng.chance(30);
                self.app.app_mut().ask_on_key = on;
            }
            13 => {
                let on = rng.chance(30);
                self.app.app_mut().ask_on_answer = on;
            }
            14 => {
                let i = rng.below(2);
                let text = rng.pick(&["", "ab", "abc", "q", "cdcd"]).to_owned();
                if let Some(want) = want.as_mut() {
                    want[i] = text.clone();
                }
                self.post_quiet(Msg::Edit(i, text), &ctx);
            }
            15 => {
                for _ in 0..rng.below(MAX_WAITS + 3) {
                    self.ctrl_v_press(&ctx);
                }
                self.release(letter("v"), ctrl(), &ctx);
            }
            16 => {
                self.ctrl_v_press(&ctx);
                self.post_ask(rng.chance(50), &ctx);
                self.release(letter("v"), ctrl(), &ctx);
            }
            _ => {
                want = None;
                self.deliver(&ctx);
            }
        }
        if let Some(want) = want {
            assert_eq!(
                self.app.app().texts,
                want,
                "{ctx}: chữ đổi ngoài câu trả lời (điều 3) | {}",
                self.trail()
            );
        }
        // Chữ dài dần vì các lần dán: rút lại cho chuỗi ngắn (thao tác của app, ngoài mô hình đích).
        for i in 0..2 {
            if self.app.app().texts[i].len() > 24 {
                self.post_quiet(Msg::Edit(i, "ab".to_owned()), &ctx);
            }
        }
        self.check(&ctx);
    }
}

/// 2.000 chuỗi thao tác ngẫu nhiên (seed cố định): đích của mọi câu trả lời theo bảng trạng thái (mục 8).
#[test]
fn clipboard_answers_follow_the_target_model() {
    let mut cover = Coverage::default();
    for case in 0..SEQUENCES {
        let seed = SEED.wrapping_add(case.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut rng = Rng(seed);
        let deliver_weight = [2, 5, 10][(case % 3) as usize];
        let mut rig = Rig::new();
        for step in 0..STEPS {
            let ctx = format!("seed {seed:#x} (chuỗi {case}, giao {deliver_weight}) bước {step}");
            rig.step(&mut rng, deliver_weight, &ctx);
        }
        let mut n = 0;
        while !rig.held.is_empty() {
            let ctx = format!("seed {seed:#x} (chuỗi {case}) giao cuối {n}");
            rig.deliver(&ctx);
            rig.check(&ctx);
            n += 1;
        }
        cover.add(&rig.cover);
    }
    println!(
        "clipboard_answers_follow_the_target_model: {SEQUENCES} chuỗi x {STEPS} bước, seed {SEED:#x}: {cover:?}"
    );
    // Mô hình phải thực sự đi qua từng trường hợp khó của bảng trạng thái.
    assert!(cover.stale_life_focused > 0, "{cover:?}");
    assert!(cover.dropped_answers > 0, "{cover:?}");
    assert!(cover.host_change_waiting > 0, "{cover:?}");
    assert!(cover.host_change_dropped > 0, "{cover:?}");
    assert!(cover.post_while_waiting > 0, "{cover:?}");
    assert!(cover.pastes > 0, "{cover:?}");
    assert!(cover.cuts_confirmed > 0, "{cover:?}");
    assert!(cover.cuts_refused > 0, "{cover:?}");
}

/// Đổi host khi `b` còn chờ câu trả lời của host cũ: câu đầu của host mới là của lần dán mới vào `a`.
#[test]
fn a_host_change_forgets_a_wait_of_the_old_host() {
    let mut rig = Rig::new();
    rig.post_quiet(Msg::Focus(1), "focus b");
    rig.ctrl_v("b xin dán ở host cũ");
    rig.post_quiet(Msg::Focus(0), "focus a");
    rig.change_host();
    assert!(
        rig.app.clipboard.queue.is_empty(),
        "đổi host còn mục của host cũ"
    );
    rig.host.put_clipboard("new");
    rig.ctrl_v("a xin dán ở host mới");
    rig.deliver("câu đầu của host mới");
    assert_eq!(rig.app.app().texts, ["abnew".to_owned(), "cd".to_owned()]);
    rig.check("cuối");
}

/// Đổi host khi hàng đã tràn (một câu phải bỏ, nhánh `Answered::Dropped`): câu đầu của host mới không bị nuốt.
#[test]
fn a_host_change_forgets_the_dropped_answers_of_the_old_host() {
    let mut rig = Rig::new();
    rig.post_quiet(Msg::Focus(0), "focus a");
    for _ in 0..=MAX_WAITS {
        rig.ctrl_v_press("loạt dán ở host cũ");
    }
    assert_eq!(rig.app.clipboard.dropped, 1);
    rig.change_host();
    assert_eq!(
        rig.app.clipboard.dropped, 0,
        "đổi host còn câu phải bỏ của host cũ"
    );
    rig.host.put_clipboard("new");
    rig.ctrl_v("a xin dán ở host mới");
    rig.deliver("câu đầu của host mới");
    assert_eq!(rig.app.app().texts, ["abnew".to_owned(), "cd".to_owned()]);
    rig.check("cuối");
}
