//! Mô hình tham chiếu ngẫu nhiên của câu trả lời clipboard (uclip-redesign, mục 8 của `changes/U-CLIPBOARD.md`): câu trả
//! lời chỉ được dùng khi tới **ngay sau** sự kiện đã xin; tới sau một sự kiện khác thì bị bỏ, không tới ô, không tới app.
//!
//! - **Host**: [`FakeHost`] (cổng cử chỉ, focus như engine). Sau mỗi sự kiện có xin, rig giao câu trả lời ngay hay giữ nó
//!   trong hàng FIFO để giao muộn; mỗi câu mang số của sự kiện đã xin. Đổi host bỏ mọi câu chưa giao.
//! - **Sự kiện**: một `App::event` của một `App` tự cài quanh `UiApp` (Codex uclip-r4): `handle`, rồi có khi `post` trong
//!   cùng sự kiện của host (engine gộp mọi lần xin của một `App::event`, và bỏ lần xin trong `App::event` của câu trả lời).
//!   `post` nhận scope mà `handle` vừa trả, hay (ngẫu nhiên) scope **cũ** của một `handle` trước đó (uclip-fix4) hoặc scope
//!   của một `UiApp` **khác** cùng số sự kiện (uclip-fix5): thông điệp vẫn chạy, host vẫn nhận lần xin đọc, nhưng UI không
//!   ghi nhận nó.
//! - **Thao tác** (PRNG `SplitMix64`, seed cố định): Ctrl+V, Ctrl+A rồi Ctrl+X (có khi kèm `post` xin đọc, đổi focus hay chép
//!   trong cùng sự kiện), giao câu cũ nhất (có khi kèm `post` xin đọc), Tab, `post` focus/blur, xin đọc, chép từ app, gỡ/thêm
//!   và đổi loại ô `a` (cùng id, đời mới), vô hiệu ô, IME preedit/kết thúc, cửa sổ mất/nhận focus (có khi host không biết),
//!   đổi clipboard, host bỏ lệnh ghi, app xin ở `on_key` hay khi nhận câu trả lời, app đổi chữ, đổi host.
//! - **Mô hình** ([`Rig::expected`]): câu **đúng hạn** khi và chỉ khi sự kiện cuối `UiApp` xử lý là sự kiện đã xin nó. Câu
//!   đúng hạn: dán vào ô đúng đời, còn focus, không vô hiệu, cửa sổ có focus; cắt xoá khi thêm đọc lại khớp chuỗi đã ghi và
//!   vùng chọn chưa đổi; tới app khi app đã xin trong sự kiện đó (ở `handle`, hay ở `post` với scope của `handle` đó). Câu
//!   muộn, và câu của lần xin chỉ có ở `post` với scope cũ hay của `UiApp` khác: không gì. Kiểm sau **mỗi** thao tác: chữ của
//!   hai ô và các câu app đã nhận bằng của mô hình (chữ không đổi ngoài câu đúng hạn và lần app tự đổi chữ).

use std::collections::VecDeque;
use std::ops::Range;

use super::{EventScope, UiApp, UiCx};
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
const SEED: u64 = 0x5EED_C11B_0003;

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
    Copy(String),
    Focus(usize),
    Blur,
}

/// Scope mà `post` của rig nhận.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scope {
    /// Của `handle` vừa chạy: lần xin được ghi nhận.
    Current,
    /// Của `handle` trước đó (uclip-fix4).
    Stale,
    /// Của một `UiApp` khác, cùng số sự kiện với scope hiện tại của rig (uclip-fix5, Codex uclip-r6).
    Foreign,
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
            Msg::Copy(text) => {
                let _ = cx.set_clipboard_text(text);
            }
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

/// Việc của ô mà mô hình dự kiến cho một lần xin.
#[derive(Clone)]
enum FieldExpect {
    Paste(Life),
    Cut {
        life: Life,
        written: String,
        selection: Range<usize>,
    },
}

/// Một câu trả lời host đã tính (ngay sau sự kiện đã xin, như engine) mà rig chưa giao.
struct Held {
    /// Số của sự kiện đã xin.
    event: u64,
    answer: Result<String, ClipboardError>,
    field: Option<FieldExpect>,
    app: bool,
    /// Ô xin ở `handle` và app `post` trong cùng sự kiện (Codex uclip-r4).
    merged: bool,
    /// Ô xin ở `handle` và app `post` xin với scope cũ (hay của `UiApp` khác) trong cùng sự kiện: câu chỉ tới ô.
    stale_merged: bool,
}

/// Lần xin mà mô hình dự kiến cho một sự kiện.
#[derive(Default)]
struct Want {
    /// Việc của ô.
    field: Option<FieldExpect>,
    /// App xin (ở `on_key`, hay ở `post` với scope của `handle` vừa rồi): câu trả lời tới app.
    app: bool,
    /// Ô xin và app `post` (scope hiện tại) trong cùng sự kiện.
    merged: bool,
    /// App xin ở `post` với scope cũ hay của `UiApp` khác: host nhận lần xin, UI không ghi nhận nó.
    stale_ask: bool,
}

/// Mô hình đã thực sự đi qua các trường hợp khó bao nhiêu lần (khẳng định ở cuối test).
#[derive(Debug, Default, Clone, Copy)]
struct Coverage {
    /// Câu đúng hạn đã dán / cắt được xác nhận / cắt đúng hạn không được xác nhận.
    pastes: usize,
    cuts_confirmed: usize,
    cuts_refused: usize,
    /// Câu muộn bị bỏ, và trong đó câu mà ô đã xin vẫn đúng đời, còn focus (cổng lúc giao sẽ cho qua).
    late: usize,
    late_target_ready: usize,
    /// Câu muộn tới khi một lần xin khác đang chờ (lỗi r1: "A xin, B xin, câu của A tới").
    late_over_newer_request: usize,
    /// Câu đúng hạn bị cổng chặn vì cửa sổ mất focus (host không biết).
    window_refused: usize,
    /// Đổi host khi còn câu chưa giao.
    host_change_held: usize,
    /// Câu đúng hạn của một sự kiện mà ô xin ở `handle` và app `post` trong cùng sự kiện (Codex uclip-r4).
    merged_timely: usize,
    /// `App::event` của câu trả lời có `post` xin đọc (engine bỏ yêu cầu đó).
    answer_posts: usize,
    /// `post` với scope cũ (uclip-fix4), và trong đó lần xin đọc.
    stale_posts: usize,
    stale_asks: usize,
    /// Câu đúng hạn của sự kiện mà ô xin ở `handle` và app xin ở `post` với scope cũ hay của `UiApp` khác: chỉ ô nhận.
    stale_merged_timely: usize,
    /// `post` với scope của `UiApp` khác (uclip-fix5), và trong đó lần xin đọc.
    foreign_posts: usize,
    foreign_asks: usize,
}

impl Coverage {
    fn add(&mut self, o: &Coverage) {
        self.pastes += o.pastes;
        self.cuts_confirmed += o.cuts_confirmed;
        self.cuts_refused += o.cuts_refused;
        self.late += o.late;
        self.late_target_ready += o.late_target_ready;
        self.late_over_newer_request += o.late_over_newer_request;
        self.window_refused += o.window_refused;
        self.host_change_held += o.host_change_held;
        self.merged_timely += o.merged_timely;
        self.answer_posts += o.answer_posts;
        self.stale_posts += o.stale_posts;
        self.stale_asks += o.stale_asks;
        self.stale_merged_timely += o.stale_merged_timely;
        self.foreign_posts += o.foreign_posts;
        self.foreign_asks += o.foreign_asks;
    }
}

/// `Modifiers` chỉ có Ctrl (không dựng bằng literal: struct có thể mở rộng ở engine).
#[allow(clippy::field_reassign_with_default)]
fn ctrl() -> Modifiers {
    let mut m = Modifiers::default();
    m.ctrl = true;
    m
}

/// `Modifiers` chỉ có Shift.
#[allow(clippy::field_reassign_with_default)]
fn shift() -> Modifiers {
    let mut m = Modifiers::default();
    m.shift = true;
    m
}

fn letter(c: &str) -> Key {
    Key::Character(c.into())
}

/// App của rig: hai ô `ab`, `cd`, không vẽ.
fn model_app(texts: [String; 2]) -> UiApp<App> {
    UiApp::new(App {
        texts,
        a_gone: false,
        a_area: false,
        disabled: [false; 2],
        ask_on_key: false,
        ask_on_answer: false,
        answers: Vec::new(),
    })
    .with_draw(false)
}

struct Rig {
    app: UiApp<App>,
    host: FakeHost,
    /// `UiApp` khác (cùng loại app) và host của nó: nguồn của scope `Scope::Foreign`.
    foreign: UiApp<App>,
    foreign_host: FakeHost,
    /// Câu host đã tính mà chưa giao, theo thứ tự xin.
    held: VecDeque<Held>,
    /// Số của sự kiện cuối `UiApp` đã xử lý (một `App::event`: `handle`, cùng `post` sau nó nếu có; mọi loại).
    event: u64,
    /// Scope mà `handle` của rig trả gần nhất: thành scope cũ ngay khi `handle` kế chạy.
    scope: Option<EventScope>,
    /// Cửa sổ có focus theo UI (`FocusChanged` cuối mà `UiApp` thấy).
    window: bool,
    /// Chữ của hai ô và các câu app đã nhận, theo mô hình.
    texts: [String; 2],
    answers: Vec<Result<String, ClipboardError>>,
    /// Chữ dở đã rời ô mà `UiApp` còn hoãn chốt (code app đã chạy, chờ khung dựng lại): như [`Rig::composing`].
    pending: Vec<(usize, Life, String)>,
    /// Phần trăm câu được giao ngay sau sự kiện đã xin.
    timely: usize,
    /// `App::event` của câu trả lời cũng `post` một lần xin đọc (engine bỏ nó).
    ask_in_answer_post: bool,
    /// `chord` có khi `post` thêm một thông điệp trong cùng sự kiện (chỉ chuỗi ngẫu nhiên; các test tất định tắt để thao
    /// tác của chúng không bị đổi).
    chord_posts: bool,
    /// `post` có khi dùng scope cũ hay của `UiApp` khác (chỉ chuỗi ngẫu nhiên, như `chord_posts`).
    stale_scopes: bool,
    /// Các thao tác đã chạy (in khi lỗi).
    log: Vec<&'static str>,
    cover: Coverage,
}

impl Rig {
    fn new(timely: usize) -> Self {
        let texts = ["ab".to_owned(), "cd".to_owned()];
        let mut rig = Self {
            app: model_app(texts.clone()),
            host: FakeHost::new(),
            foreign: model_app(texts.clone()),
            foreign_host: FakeHost::new(),
            held: VecDeque::new(),
            event: 0,
            scope: None,
            window: true,
            texts,
            answers: Vec::new(),
            pending: Vec::new(),
            timely,
            ask_in_answer_post: false,
            chord_posts: false,
            stale_scopes: false,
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
        self.handle_post(event, None)
    }

    /// Một `App::event` của `App` tự cài: `handle(event)`, rồi `post([msg])` nếu có, cùng một sự kiện của host (cùng ranh
    /// giới clipboard), với scope mà `handle` vừa trả, scope của `handle` trước đó, hay scope của `UiApp` khác ([`Scope`]).
    /// Trả câu trả lời mà sự kiện đã xin, tính sau cả `handle` lẫn `post` (như engine).
    fn handle_post(
        &mut self,
        event: PlatformEvent,
        post: Option<(Msg, Scope)>,
    ) -> Option<Result<String, ClipboardError>> {
        self.event += 1;
        if let PlatformEvent::FocusChanged(focused) = event {
            self.window = focused;
        }
        let composing = self.composing();
        self.host.begin_event(&event);
        let old = self.scope;
        let scope = self.app.handle(event.clone(), &mut self.host);
        self.scope = Some(scope);
        if let Some((msg, kind)) = post {
            let scope = match kind {
                Scope::Current => scope,
                Scope::Stale => old.expect("rig đã gọi `handle` từ khung đầu"),
                Scope::Foreign => self.foreign_scope(),
            };
            self.app.post(scope, [msg], &mut self.host);
        }
        let _ = self.host.end_event(&event);
        if let Some(lost) = composing
            && self.focused_field() != Some(lost.0)
        {
            self.pending.push(lost);
        }
        // Chỉ được hoãn khi state có thể cũ hơn app, và khung kế phải chốt xong.
        if self.app.interrupted.is_empty() {
            for (i, life, text) in std::mem::take(&mut self.pending) {
                if self.life(i) == Some(life) && !self.app.app().disabled[i] {
                    self.texts[i] = text;
                }
            }
        } else {
            assert!(self.app.view_stale, "hoãn chốt khi `view` còn mới");
            assert!(
                !matches!(event, PlatformEvent::RedrawRequested),
                "khung dựng lại không chốt chữ đang chờ"
            );
        }
        self.host.take_clipboard_answer()
    }

    /// Ô đang soạn, đời của nó, và chuỗi của nó nếu chữ dở được chốt: ô còn sống mất focus thì nhận chuỗi này (ui#66).
    fn composing(&self) -> Option<(usize, Life, String)> {
        let i = self.focused_field()?;
        let edit = self.edit(i)?;
        let (text, sel) = (edit.text(), edit.selection());
        let preedit = &edit.preedit()?.text;
        let committed = format!("{}{preedit}{}", &text[..sel.start], &text[sel.end..]);
        Some((i, self.life(i)?, committed))
    }

    /// Scope của `UiApp` khác ngay sau một `handle` của nó, cùng số sự kiện với scope hiện tại của rig: hai `UiApp` qua cùng
    /// số lần `handle`.
    fn foreign_scope(&mut self) -> EventScope {
        self.foreign.scope = self.app.scope.wrapping_sub(1);
        self.foreign
            .handle(PlatformEvent::Woken, &mut self.foreign_host)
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

    /// Ô `i` có trong cây và không vô hiệu (mọi thao tác đổi cây đều vẽ lại ngay nên khớp khung đã chốt).
    fn accepts(&self, i: usize) -> bool {
        let app = self.app.app();
        (i == 1 || !app.a_gone) && !app.disabled[i]
    }

    /// Ô đang focus, nhận phím và không có preedit: ô sẽ xin việc clipboard cho phím của nó.
    fn typing_field(&self) -> Option<usize> {
        self.focused_field()
            .filter(|&i| self.accepts(i))
            .filter(|&i| self.edit(i).is_some_and(|e| e.preedit().is_none()))
    }

    /// Ô của đời `life` nếu đời đó còn sống, đang focus, nhận phím, và cửa sổ có focus (cổng lúc giao).
    fn ready(&self, life: &Life) -> Option<usize> {
        let i = (0..2).find(|&i| field(i) == life.id)?;
        let live = self.life(i).as_ref() == Some(life)
            && self.focused_field() == Some(i)
            && self.accepts(i);
        (live && self.window).then_some(i)
    }

    /// Mô hình tham chiếu: chữ của hai ô sau câu `held`, và app có nhận nó không.
    fn expected(&mut self, held: &Held) -> ([String; 2], bool) {
        let mut want = self.texts.clone();
        if held.event != self.event {
            self.cover.late += 1;
            if let Some(FieldExpect::Paste(life) | FieldExpect::Cut { life, .. }) = &held.field
                && self.ready(life).is_some()
            {
                self.cover.late_target_ready += 1;
            }
            if self.held.iter().any(|h| h.event == self.event) {
                self.cover.late_over_newer_request += 1;
            }
            return (want, false);
        }
        if held.merged {
            self.cover.merged_timely += 1;
        }
        if held.stale_merged {
            self.cover.stale_merged_timely += 1;
        }
        match &held.field {
            Some(FieldExpect::Paste(life)) => {
                if let Ok(text) = &held.answer {
                    match self.ready(life) {
                        Some(i) => {
                            let edit = self.edit(i).expect("ô đang focus có state soạn thảo");
                            let (old, s) = (edit.text(), edit.selection());
                            want[i] = format!("{}{}{}", &old[..s.start], text, &old[s.end..]);
                            self.cover.pastes += 1;
                        }
                        None if !self.window => self.cover.window_refused += 1,
                        None => {}
                    }
                }
            }
            Some(FieldExpect::Cut {
                life,
                written,
                selection,
            }) => {
                let confirmed = matches!(&held.answer, Ok(read) if read == written);
                let target = self.ready(life).filter(|&i| {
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
        (want, held.app)
    }

    /// Ghi nhận câu trả lời của sự kiện vừa chạy (nếu có), kiểm nó có đúng khi ô hay app dự kiến xin (kể cả lần xin chỉ có
    /// ở host: `post` với scope cũ hay của `UiApp` khác); rồi giao ngay (`timely`%) hay giữ lại. Câu mà UI không chờ (chỉ lần xin với scope cũ)
    /// luôn được giao ngay: host đúng hợp đồng (mục 10).
    fn asked(
        &mut self,
        answer: Option<Result<String, ClipboardError>>,
        want: Want,
        rng: &mut Rng,
        ctx: &str,
    ) {
        let waited = want.field.is_some() || want.app;
        assert_eq!(
            answer.is_some(),
            waited || want.stale_ask,
            "{ctx}: host có lần xin đọc khác mô hình (ô {}, app {}, scope cũ {}; focus {:?}) | {}",
            want.field.is_some(),
            want.app,
            want.stale_ask,
            self.app.runtime().focused(),
            self.trail()
        );
        if let Some(answer) = answer {
            let stale_merged = want.field.is_some() && want.stale_ask;
            self.held.push_back(Held {
                event: self.event,
                answer,
                field: want.field,
                app: want.app,
                merged: want.merged,
                stale_merged,
            });
            if !waited || rng.chance(self.timely) {
                self.deliver(ctx);
            }
        }
    }

    /// Scope mà `post` dùng: chỉ khi `stale_scopes`, 30% là scope không ghi nhận lần xin, chia đều giữa scope cũ (của
    /// `handle` trước lần gần nhất) và scope của `UiApp` khác. Thông điệp xin đọc chỉ dùng scope đó khi host không giữ câu
    /// nào: lần xin đó chỉ có ở host (UI không ghi nhận nó), nên câu của nó phải tới ngay sau sự kiện; tới muộn, sau một câu
    /// khác, thì UI không phân biệt được (giới hạn ở mục 10).
    fn stale_scope(&mut self, msg: &Msg, rng: &mut Rng) -> Scope {
        let wrong =
            self.stale_scopes && rng.chance(30) && (*msg != Msg::Ask || self.held.is_empty());
        if !wrong {
            return Scope::Current;
        }
        let ask = usize::from(*msg == Msg::Ask);
        if rng.chance(50) {
            self.log.push("+scope của UiApp khác");
            self.cover.foreign_posts += 1;
            self.cover.foreign_asks += ask;
            Scope::Foreign
        } else {
            self.log.push("+scope cũ");
            self.cover.stale_posts += 1;
            self.cover.stale_asks += ask;
            Scope::Stale
        }
    }

    /// Giao câu cũ nhất mà host đang giữ (FIFO, như engine), theo mô hình.
    fn deliver(&mut self, ctx: &str) {
        let Some(held) = self.held.pop_front() else {
            return;
        };
        let (want, app) = self.expected(&held);
        let post = self
            .ask_in_answer_post
            .then_some((Msg::Ask, Scope::Current));
        if post.is_some() {
            self.cover.answer_posts += 1;
        }
        let again = self.handle_post(PlatformEvent::ClipboardText(held.answer.clone()), post);
        assert!(
            again.is_none(),
            "{ctx}: lần xin trong lúc xử lý câu trả lời có câu trả lời | {}",
            self.trail()
        );
        self.texts = want;
        if app {
            self.answers.push(held.answer);
        }
        self.check(ctx);
    }

    /// Chữ của hai ô và các câu app đã nhận bằng của mô hình.
    fn check(&self, ctx: &str) {
        assert_eq!(
            self.app.app().texts,
            self.texts,
            "{ctx}: chữ của các ô khác mô hình | {}",
            self.trail()
        );
        assert_eq!(
            self.app.app().answers,
            self.answers,
            "{ctx}: câu app nhận khác mô hình | {}",
            self.trail()
        );
        // Trạng thái của `UiApp`: mỗi câu host còn giữ là của lần xin đang chờ (sự kiện cuối) hay của một lần đã hết hạn.
        let wait = &self.app.clipboard;
        assert_eq!(
            wait.late + usize::from(wait.awaiting.is_some()),
            self.held.len(),
            "{ctx}: số lần xin UI chờ (late {}, đang chờ {}) khác số câu host giữ | {}",
            wait.late,
            wait.awaiting.is_some(),
            self.trail()
        );
    }

    /// Nhấn `key` (ô dự kiến xin `field`; có khi app `post` thêm một thông điệp trong cùng sự kiện), giao hay giữ câu trả
    /// lời, rồi nhả.
    fn chord(
        &mut self,
        key: Key,
        m: Modifiers,
        field: Option<FieldExpect>,
        rng: &mut Rng,
        ctx: &str,
    ) {
        let post = (self.chord_posts && rng.chance(25)).then(|| match rng.below(4) {
            0 | 1 => Msg::Ask,
            2 => Msg::Focus(rng.below(2)),
            _ => Msg::Copy(rng.pick(&["ab", "q"]).to_owned()),
        });
        if let Some(msg) = &post {
            self.log.push(match msg {
                Msg::Ask => "+post xin",
                Msg::Focus(_) => "+post focus",
                _ => "+post chép",
            });
        }
        let scope = match &post {
            Some(msg) => self.stale_scope(msg, rng),
            None => Scope::Current,
        };
        let stale = scope != Scope::Current;
        let ask = post == Some(Msg::Ask);
        let want = Want {
            app: self.app.app().ask_on_key || (ask && !stale),
            merged: field.is_some() && post.is_some() && !stale,
            stale_ask: ask && stale,
            field,
        };
        let event = PlatformEvent::key(key.clone(), ButtonState::Pressed, false, m);
        let answer = self.handle_post(event, post.map(|msg| (msg, scope)));
        self.asked(answer, want, rng, ctx);
        self.pump();
        let answer = self.handle(PlatformEvent::key(key, ButtonState::Released, false, m));
        assert!(
            answer.is_none(),
            "{ctx}: lần nhả phím xin đọc | {}",
            self.trail()
        );
        self.pump();
    }

    fn ctrl_v(&mut self, rng: &mut Rng, ctx: &str) {
        let field = self
            .typing_field()
            .and_then(|i| self.life(i))
            .map(FieldExpect::Paste);
        self.chord(letter("v"), ctrl(), field, rng, ctx);
    }

    fn ctrl_x(&mut self, rng: &mut Rng, ctx: &str) {
        let field = self.typing_field().and_then(|i| {
            let edit = self.edit(i)?;
            let selection = edit.selection();
            (!selection.is_empty()).then_some(())?;
            Some(FieldExpect::Cut {
                life: self.life(i)?,
                written: edit.selected_text().to_owned(),
                selection,
            })
        });
        self.chord(letter("x"), ctrl(), field, rng, ctx);
    }

    /// `post` một thông điệp ở một sự kiện mới (`handle` của lần nhả nút chính ở chỗ trống, hay `Woken`, rồi `post`).
    fn post_msg(&mut self, msg: Msg, gesture: bool, rng: &mut Rng, ctx: &str) {
        let event = if gesture {
            PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state: ButtonState::Released,
                position: Point::new(395.0, 295.0),
            }
        } else {
            PlatformEvent::Woken
        };
        let scope = self.stale_scope(&msg, rng);
        let stale = scope != Scope::Current;
        let ask = msg == Msg::Ask;
        let want = Want {
            app: ask && !stale,
            stale_ask: ask && stale,
            ..Want::default()
        };
        let answer = self.handle_post(event, Some((msg, scope)));
        self.asked(answer, want, rng, ctx);
        self.pump();
    }

    /// Đổi host: engine mới (`begin_rerun`), clipboard của hệ thống giữ nguyên, câu chưa giao của host cũ mất.
    fn change_host(&mut self) {
        if !self.held.is_empty() {
            self.cover.host_change_held += 1;
        }
        let clipboard = self.host.clipboard().map(str::to_owned);
        self.app.begin_rerun();
        self.host = FakeHost::new();
        if let Some(text) = clipboard {
            self.host.put_clipboard(text);
        }
        // Focus của cửa sổ theo UI giữ nguyên qua đổi host (`begin_rerun` không đụng nó).
        self.held.clear();
        // Chữ còn hoãn bị bỏ cùng phiên IME của host cũ.
        self.pending.clear();
        self.start();
    }

    /// Một thao tác ngẫu nhiên, rồi kiểm.
    fn step(&mut self, rng: &mut Rng, ctx: &str) {
        let op = rng.below(22);
        let name = match op {
            0..=2 => "ctrl+v",
            3 | 4 => "ctrl+a ctrl+x",
            5 => "tab",
            6 => "focus/blur",
            7 => "post xin",
            8 => "chép từ app",
            9 => "gỡ/thêm a",
            10 => "đổi loại a",
            11 => "vô hiệu",
            12 => "ime",
            13 => "cửa sổ focus",
            14 => "clipboard",
            15 => "ghi Ignore/Store",
            16 => "đổi host",
            17 => "app xin ở on_key/khi nhận/post khi nhận",
            18 => "app đổi chữ",
            _ => "giao",
        };
        self.log.push(name);
        let ctx = format!("{ctx} [{name}]");
        match op {
            0..=2 => self.ctrl_v(rng, &ctx),
            3 | 4 => {
                self.chord(letter("a"), ctrl(), None, rng, &ctx);
                self.ctrl_x(rng, &ctx);
            }
            5 => self.chord(
                Key::Named(NamedKey::Tab),
                Modifiers::default(),
                None,
                rng,
                &ctx,
            ),
            6 => {
                let msg = match rng.below(3) {
                    2 => Msg::Blur,
                    i => Msg::Focus(i),
                };
                self.post_msg(msg, false, rng, &ctx);
            }
            7 => {
                let gesture = rng.chance(70);
                self.post_msg(Msg::Ask, gesture, rng, &ctx);
            }
            8 => {
                let text = rng.pick(&["ab", "q", "zz"]).to_owned();
                self.post_msg(Msg::Copy(text), false, rng, &ctx);
            }
            9 => self.rebuild(|a| a.a_gone = !a.a_gone),
            10 => self.rebuild(|a| a.a_area = !a.a_area),
            11 => {
                let i = rng.below(2);
                self.rebuild(|a| a.disabled[i] = !a.disabled[i]);
            }
            12 => {
                let event = if rng.chance(60) {
                    assert!(self.handle(PlatformEvent::ImeEnabled).is_none());
                    PlatformEvent::ImePreedit {
                        text: "ng".to_owned(),
                        cursor: Some((2, 2)),
                    }
                } else {
                    PlatformEvent::ImeDisabled
                };
                assert!(self.handle(event).is_none());
                self.pump();
            }
            13 => {
                let focused = !self.window;
                if focused || rng.chance(50) {
                    assert!(self.handle(PlatformEvent::FocusChanged(focused)).is_none());
                } else {
                    // Host không biết cửa sổ mất focus: nó vẫn cho đọc, chỉ cổng lúc giao của UI chặn.
                    self.event += 1;
                    self.window = false;
                    let scope = self
                        .app
                        .handle(PlatformEvent::FocusChanged(false), &mut self.host);
                    self.scope = Some(scope);
                }
                self.pump();
            }
            14 => {
                let text = rng.pick(&["xy", "ab", "abc", "cd", "q", "", "TEXT"]);
                let text = match text {
                    "TEXT" => self.texts[rng.below(2)].clone(),
                    other => other.to_owned(),
                };
                self.host.put_clipboard(text);
            }
            15 => self.host.set_clipboard_write(if rng.chance(30) {
                FakeClipboardWrite::Ignore
            } else {
                FakeClipboardWrite::Store
            }),
            16 => {
                if rng.chance(40) {
                    self.change_host();
                }
            }
            17 => {
                let on = rng.chance(30);
                match rng.below(3) {
                    0 => self.app.app_mut().ask_on_key = on,
                    1 => self.app.app_mut().ask_on_answer = on,
                    _ => self.ask_in_answer_post = on,
                }
            }
            18 => {
                let i = rng.below(2);
                let text = rng.pick(&["", "ab", "abc", "q", "cdcd"]).to_owned();
                self.texts[i] = text.clone();
                self.post_msg(Msg::Edit(i, text), false, rng, &ctx);
            }
            _ => self.deliver(&ctx),
        }
        // Chữ dài dần vì các lần dán: rút lại cho chuỗi ngắn (thao tác của app).
        for i in 0..2 {
            if self.texts[i].len() > 24 {
                self.texts[i] = "ab".to_owned();
                self.post_msg(Msg::Edit(i, "ab".to_owned()), false, rng, &ctx);
            }
        }
        self.check(&ctx);
    }
}

/// 2.000 chuỗi thao tác ngẫu nhiên (seed cố định): mọi câu trả lời theo bảng trạng thái (mục 8).
#[test]
fn clipboard_answers_follow_the_immediate_answer_model() {
    let mut cover = Coverage::default();
    for case in 0..SEQUENCES {
        let seed = SEED.wrapping_add(case.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut rng = Rng(seed);
        let timely = [30, 60, 90][(case % 3) as usize];
        let mut rig = Rig::new(timely);
        rig.chord_posts = true;
        rig.stale_scopes = true;
        for step in 0..STEPS {
            let ctx = format!("seed {seed:#x} (chuỗi {case}, đúng hạn {timely}%) bước {step}");
            rig.step(&mut rng, &ctx);
        }
        let mut n = 0;
        while !rig.held.is_empty() {
            rig.deliver(&format!("seed {seed:#x} (chuỗi {case}) giao cuối {n}"));
            n += 1;
        }
        cover.add(&rig.cover);
    }
    println!(
        "clipboard_answers_follow_the_immediate_answer_model: {SEQUENCES} chuỗi x {STEPS} bước, seed {SEED:#x}: {cover:?}"
    );
    // Mô hình phải thực sự đi qua từng trường hợp khó của bảng trạng thái.
    assert!(cover.pastes > 0, "{cover:?}");
    assert!(cover.cuts_confirmed > 0, "{cover:?}");
    assert!(cover.cuts_refused > 0, "{cover:?}");
    assert!(cover.late_target_ready > 0, "{cover:?}");
    assert!(cover.late_over_newer_request > 0, "{cover:?}");
    assert!(cover.window_refused > 0, "{cover:?}");
    assert!(cover.host_change_held > 0, "{cover:?}");
    assert!(cover.merged_timely > 0, "{cover:?}");
    assert!(cover.answer_posts > 0, "{cover:?}");
    assert!(cover.stale_posts > 0, "{cover:?}");
    assert!(cover.stale_asks > 0, "{cover:?}");
    assert!(cover.stale_merged_timely > 0, "{cover:?}");
    assert!(cover.foreign_posts > 0, "{cover:?}");
    assert!(cover.foreign_asks > 0, "{cover:?}");
}

/// Đổi host khi lần dán của host cũ chưa có câu trả lời: câu đầu tới trên host mới (trước mọi sự kiện khác) không dán.
#[test]
fn a_host_change_forgets_the_wait_of_the_old_host() {
    let mut rig = Rig::new(0);
    let mut rng = Rng(1);
    rig.post_msg(Msg::Focus(0), false, &mut rng, "focus a");
    let answer = rig.handle(PlatformEvent::key(
        letter("v"),
        ButtonState::Pressed,
        false,
        ctrl(),
    ));
    assert_eq!(answer, Some(Ok("xy".to_owned())));
    rig.app.begin_rerun();
    rig.host = FakeHost::new();
    assert!(
        rig.handle(PlatformEvent::ClipboardText(Ok("xy".to_owned())))
            .is_none()
    );
    assert_eq!(rig.app.app().texts, ["ab".to_owned(), "cd".to_owned()]);
}

/// Đổi host khi một câu muộn của host cũ còn nợ: lần dán đúng hạn đầu tiên trên host mới vẫn dán.
#[test]
fn a_host_change_forgets_the_late_answers_of_the_old_host() {
    let mut rig = Rig::new(0);
    let mut rng = Rng(1);
    rig.post_msg(Msg::Focus(0), false, &mut rng, "focus a");
    rig.ctrl_v(&mut rng, "a xin dán ở host cũ, câu bị giữ");
    assert_eq!(rig.held.len(), 1);
    rig.change_host();
    rig.post_msg(Msg::Focus(0), false, &mut rng, "focus a");
    rig.host.put_clipboard("new");
    rig.timely = 100;
    rig.ctrl_v(&mut rng, "a xin dán ở host mới");
    assert_eq!(rig.app.app().texts, ["abnew".to_owned(), "cd".to_owned()]);
}

/// Lớp thứ hai (`UiApp::answer_gate`, so vùng chọn của cắt): câu trả lời đúng hạn tới ngay sau sự kiện đã xin, nên không sự
/// kiện nào đổi được ô giữa chừng. Test trong crate gỡ lần xin đang chờ, đổi trạng thái bằng các sự kiện, rồi đặt lại lần xin
/// như thể nó chưa hết hạn: cổng vẫn phải chặn. Trả chữ của hai ô sau câu trả lời.
fn answer_across(cut: bool, change: impl FnOnce(&mut Rig)) -> [String; 2] {
    let mut rig = Rig::new(0);
    let mut rng = Rng(1);
    rig.post_msg(Msg::Focus(0), false, &mut rng, "focus a");
    let key = if cut {
        rig.chord(letter("a"), ctrl(), None, &mut rng, "ctrl+a");
        letter("x")
    } else {
        letter("v")
    };
    let answer = rig
        .handle(PlatformEvent::key(key, ButtonState::Pressed, false, ctrl()))
        .expect("ô đã xin đọc");
    let waiting = rig.app.clipboard.awaiting.take();
    assert!(waiting.is_some());
    change(&mut rig);
    assert_eq!(rig.app.clipboard.late, 0);
    rig.app.clipboard.awaiting = waiting;
    assert!(rig.handle(PlatformEvent::ClipboardText(answer)).is_none());
    rig.app.app().texts.clone()
}

#[test]
fn the_answer_gate_refuses_a_changed_target() {
    let untouched = || ["ab".to_owned(), "cd".to_owned()];
    let mut rng = Rng(2);
    // Đối chứng: không đổi gì thì dán, và cắt xoá.
    assert_eq!(
        answer_across(false, |_| {}),
        ["abxy".to_owned(), "cd".to_owned()]
    );
    assert_eq!(
        answer_across(true, |_| {}),
        [String::new(), "cd".to_owned()]
    );
    for cut in [false, true] {
        // Ô mới cùng id (gỡ rồi thêm lại), đang focus: đời khác.
        let replaced = answer_across(cut, |rig| {
            rig.rebuild(|a| a.a_gone = true);
            rig.rebuild(|a| a.a_gone = false);
            rig.post_msg(Msg::Focus(0), false, &mut Rng(3), "focus a mới");
            if cut {
                rig.chord(letter("a"), ctrl(), None, &mut Rng(4), "ctrl+a");
            }
            assert_eq!(rig.focused_field(), Some(0));
        });
        assert_eq!(replaced, untouched(), "cut {cut}: ô mới cùng id");
        // Ô đã xin mất focus.
        let moved = answer_across(cut, |rig| {
            rig.post_msg(Msg::Focus(1), false, &mut Rng(5), "focus b");
        });
        assert_eq!(moved, untouched(), "cut {cut}: ô mất focus");
        // Cửa sổ mất focus (host không biết).
        let unfocused = answer_across(cut, |rig| {
            rig.app
                .handle(PlatformEvent::FocusChanged(false), &mut rig.host);
        });
        assert_eq!(unfocused, untouched(), "cut {cut}: cửa sổ mất focus");
    }
    // Cắt: vùng chọn đã đổi.
    let reselected = answer_across(true, |rig| {
        rig.chord(
            Key::Named(NamedKey::ArrowLeft),
            shift(),
            None,
            &mut rng,
            "shift+←",
        );
    });
    assert_eq!(reselected, untouched(), "cắt: vùng chọn đã đổi");
}

/// Nên sửa của Codex uclip-r6 (uclip-fix5): ô đã xin bị vô hiệu trước câu trả lời (khung đã dựng lại), câu trả lời như thể
/// vẫn đúng hạn: cổng lúc giao chặn, dán không vào, cắt không xoá. `a_field_disabled_before_the_answer_gets_nothing` của test
/// tích hợp chỉ kiểm phần hết hạn: ở đó câu trả lời tới sau `RedrawRequested` nên bị bỏ trước khi tới cổng. Ô vô hiệu mất
/// focus ở lần dựng lại (đời giữ nguyên), nên trong cổng chính điều kiện "ô còn focus" chặn; điều kiện vô hiệu của cổng
/// (`dispatch::text_input_event`) trùng với nó ở đây.
#[test]
fn the_answer_gate_refuses_a_disabled_field() {
    let untouched = || ["ab".to_owned(), "cd".to_owned()];
    for cut in [false, true] {
        let disabled = answer_across(cut, |rig| {
            let before = rig.life(0);
            rig.rebuild(|a| a.disabled[0] = true);
            assert_eq!(rig.focused_field(), None, "cut {cut}: ô vô hiệu mất focus");
            assert_eq!(rig.life(0), before, "cut {cut}: ô vô hiệu giữ đời");
        });
        assert_eq!(disabled, untouched(), "cut {cut}: ô vô hiệu");
    }
}
