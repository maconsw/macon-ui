//! Test của ô nhập văn bản `TextInput` (U8b) qua `UiApp` thật (`Harness`, `FakeHost`): gõ phím và IME (preedit, chốt
//! chữ) qua cùng một cổng, grapheme và UTF-8, Ctrl+mũi tên, vùng chọn, chuột, `set_ime_cursor_area`, nhấp nháy, Enter,
//! Esc trong modal, phạm vi modal, `ScrollView`, giá trị có điều khiển, `max_len`, vô hiệu, hook `caret_metrics`,
//! golden. Thuần CPU: đo giả 0,5 em/ký tự (chữ body 14 → 7 dp/ký tự, dòng 17,5 dp), không font, không GPU.
//!
//! **Mọi test IME ở đây (preedit kiểu Telex, chốt chữ) đưa sự kiện giả lập qua `Harness`/`FakeHost` theo hợp đồng của
//! engine; chưa có test nào dùng IME thật.** Kiểm Telex, Unikey, IME tiếng Nhật trên cửa sổ thật còn chờ kiểm tay
//! (`examples/form.rs`).
//!
//! Golden nằm ở `tests/golden/text_input/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use macon_ui::app::{UiApp, UiCx, UiError};
use macon_ui::components::Element;
use macon_ui::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, MAX_CLIP_DEPTH, Primitive, RectPrimitive,
};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::scheduler::TimerId;
use macon_ui::engine::text::TextStyle;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::styles::contrast_ratio;
use macon_ui::testing::{
    FakeHost, Harness, assert_golden, audit_targets, audit_text_sizes, dump_display_list,
};
use macon_ui::themes::Theme;
use macon_ui::widgets::canvas::{Canvas, CanvasPaint};
use macon_ui::widgets::list::{ListItem, ListView};
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::text_input::{CaretMetrics, TextInput};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
/// Bề rộng ô `name`: vùng nội dung 8..192 (đệm ngang `spacing.sm` = 8).
const WIDTH: f32 = 200.0;
/// Bước của bản đo giả cho chữ body 14.
const ADV: f32 = 7.0;
/// Hộp con trỏ (1 dp × một dòng body) trong bản dump.
const CARET: &str = "1.00x17.50";

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Change(String),
    Set(String),
    Submit,
    Cancel,
    Open,
    Dismiss,
    DialogChange(String),
    Ok,
    /// `UiCx::blur` (r4: đổi focus giữa một lô thông điệp).
    Blur,
    /// `UiCx::focus` tới ô `name`.
    FocusName,
}

/// App thử: ô `main/name` (có điều khiển), nút `main/ok`, tuỳ chọn modal `dialog` chứa ô `dialog/body/dlg`.
struct Form {
    value: String,
    accept: bool,
    changes: Vec<String>,
    submits: usize,
    cancels: usize,
    dismisses: usize,
    oks: usize,
    placeholder: String,
    max_len: Option<usize>,
    disabled: bool,
    submit: bool,
    width: f32,
    modal: bool,
    dialog_value: String,
    dialog_cancel: bool,
    /// Modal có `on_dismiss` (Esc ngoài ô, bấm nền mờ).
    dismiss: bool,
    /// Sự kiện tới `on_platform_event` (để chứng minh đầu vào của ô không rò ra app).
    leaked: Vec<String>,
    /// Chu kỳ nhấp nháy của theme (`None`: của `Theme::light`).
    blink: Option<Duration>,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            value: String::new(),
            accept: true,
            changes: Vec::new(),
            submits: 0,
            cancels: 0,
            dismisses: 0,
            oks: 0,
            placeholder: "Họ tên".to_owned(),
            max_len: None,
            disabled: false,
            submit: false,
            width: WIDTH,
            modal: false,
            dialog_value: String::new(),
            dialog_cancel: false,
            dismiss: true,
            leaked: Vec::new(),
            blink: None,
        }
    }
}

impl Form {
    fn with_value(value: &str) -> Self {
        Self {
            value: value.to_owned(),
            ..Self::default()
        }
    }
}

impl Ui for Form {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Change(s) => {
                self.changes.push(s.clone());
                if self.accept {
                    self.value = s;
                }
            }
            Msg::Set(s) => self.value = s,
            Msg::Submit => self.submits += 1,
            Msg::Cancel => self.cancels += 1,
            Msg::Open => self.modal = true,
            Msg::Dismiss => {
                self.dismisses += 1;
                self.modal = false;
            }
            Msg::DialogChange(s) => self.dialog_value = s,
            Msg::Ok => self.oks += 1,
            Msg::Blur | Msg::FocusName => {}
        }
    }

    fn theme(&self) -> Theme {
        let mut theme = Theme::light();
        if let Some(period) = self.blink {
            theme.motion.caret_blink = period;
        }
        theme
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Blur => cx.blur(),
            Msg::FocusName => {
                cx.focus(&name());
            }
            other => self.update(other),
        }
    }

    fn view(&self) -> Element<Msg> {
        let mut input =
            TextInput::new(self.value.clone(), Msg::Change).placeholder(&self.placeholder);
        if let Some(n) = self.max_len {
            input = input.max_len(n);
        }
        if self.submit {
            input = input.on_submit(Msg::Submit);
        }
        let main = Element::column(vec![
            Element::text_input(input)
                .with_key("name")
                .width(Length::Fixed(self.width))
                .disabled(self.disabled),
            Element::button("OK", Msg::Ok).with_key("ok"),
        ])
        .with_key("main");
        let mut layers = vec![main];
        if self.modal {
            let mut dlg = TextInput::new(self.dialog_value.clone(), Msg::DialogChange);
            if self.dialog_cancel {
                dlg = dlg.on_cancel(Msg::Cancel);
            }
            let body =
                Element::column(vec![Element::text_input(dlg).with_key("dlg")]).with_key("body");
            let mut modal = Modal::new(body).width(Length::Fixed(240.0));
            if self.dismiss {
                modal = modal.on_dismiss(Msg::Dismiss);
            }
            layers.push(Element::modal(modal).with_key("dialog"));
        }
        Element::stack(layers)
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Key { .. }
            | PlatformEvent::TextInput(_)
            | PlatformEvent::ImePreedit { .. }
            | PlatformEvent::ImeDisabled => self.leaked.push(format!("{event:?}")),
            _ => {}
        }
        EventFlow::Continue
    }
}

fn name() -> WidgetId {
    WidgetId::from_keys(["main", "name"])
}

fn ok_button() -> WidgetId {
    WidgetId::from_keys(["main", "ok"])
}

fn dlg() -> WidgetId {
    WidgetId::from_keys(["dialog", "body", "dlg"])
}

fn harness(app: Form) -> Harness<Form> {
    Harness::new(app, VIEWPORT)
}

/// Ô `name` được focus bằng Tab (không qua chuột: không có hẹn nhấp đúp).
fn focused(app: Form) -> Harness<Form> {
    let mut h = harness(app);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(name()));
    h
}

// Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
#[allow(clippy::field_reassign_with_default)]
fn mods(ctrl: bool, shift: bool) -> Modifiers {
    let mut m = Modifiers::default();
    m.ctrl = ctrl;
    m.shift = shift;
    m
}

/// Gõ từng ký tự như engine phát với bàn phím thật: `Key { text: Some(c) }`, `TextInput(c)`, rồi lần nhả.
fn type_keys(h: &mut Harness<Form>, s: &str) {
    for c in s.chars() {
        let key = Key::Character(c.to_string());
        h.send(
            PlatformEvent::key(
                key.clone(),
                ButtonState::Pressed,
                false,
                Modifiers::default(),
            )
            .with_text(c.to_string()),
        );
        h.send(PlatformEvent::TextInput(c.to_string()));
        h.send(PlatformEvent::key(
            key,
            ButtonState::Released,
            false,
            Modifiers::default(),
        ));
    }
}

/// Nhấn (có thể lặp) rồi nhả một phím có tên kèm phím bổ trợ.
fn named(h: &mut Harness<Form>, k: NamedKey, ctrl: bool, shift: bool) {
    let m = mods(ctrl, shift);
    h.send(PlatformEvent::key(
        Key::Named(k),
        ButtonState::Pressed,
        false,
        m,
    ));
    h.send(PlatformEvent::key(
        Key::Named(k),
        ButtonState::Released,
        false,
        m,
    ));
}

fn value(h: &Harness<Form>) -> &str {
    &h.app().value
}

fn dump(h: &Harness<Form>) -> String {
    dump_display_list(h.presented().expect("đã vẽ"))
}

/// Vùng nội dung của ô `id` (hộp trừ đệm ngang 8 dp).
fn content_x<A: Ui>(h: &Harness<A>, id: &WidgetId) -> f32
where
    A::Msg: Clone + 'static,
{
    h.rect_of(id).expect("ô có trong cây").origin.x + 8.0
}

fn finite(r: Rect) -> bool {
    [r.origin.x, r.origin.y, r.size.width, r.size.height]
        .iter()
        .all(|v| v.is_finite())
}

fn inside(inner: Rect, outer: Rect) -> bool {
    inner.origin.x >= outer.origin.x - 1e-3
        && inner.origin.y >= outer.origin.y - 1e-3
        && inner.origin.x + inner.size.width <= outer.origin.x + outer.size.width + 1e-3
        && inner.origin.y + inner.size.height <= outer.origin.y + outer.size.height + 1e-3
}

fn ime(h: &Harness<Form>) -> Rect {
    h.host().ime_area().expect("đã báo vùng IME")
}

fn blink() -> Duration {
    Theme::light().motion.caret_blink
}

// ---------------------------------------------------------------------------------------------
// Gõ chữ và IME
// ---------------------------------------------------------------------------------------------

#[test]
fn typing_viet_nam_via_key_text_and_text_input_inserts_each_character_once() {
    let mut h = focused(Form::default());
    type_keys(&mut h, "Việt Nam");
    assert_eq!(value(&h), "Việt Nam");
    assert_eq!(h.app().changes.len(), "Việt Nam".chars().count());
    assert_eq!(h.app().changes.last().map(String::as_str), Some("Việt Nam"));
    assert!(
        h.app().leaked.is_empty(),
        "đầu vào của ô không được tới on_platform_event: {:?}",
        h.app().leaked
    );
}

#[test]
fn independent_text_input_commit_inserts_viet_nam() {
    let mut h = focused(Form::default());
    h.type_text("Việt").type_text(" ").type_text("Nam");
    assert_eq!(value(&h), "Việt Nam");
    assert_eq!(h.app().changes, ["Việt", "Việt ", "Việt Nam"]);
}

/// Chuỗi preedit kiểu Telex **giả lập** (không phải Telex hay Unikey thật): kiểm hợp đồng sự kiện, không kiểm IME thật.
#[test]
fn telex_preedit_then_commit_emits_on_change_only_for_the_commit() {
    let mut h = focused(Form::default());
    for step in ["V", "Vi", "Vie", "Viê", "Việ", "Việt"] {
        h.ime_preedit(step, Some((step.len(), step.len())));
        assert_eq!(value(&h), "", "preedit không đổi chuỗi đã chốt");
        assert!(
            dump(&h).contains(&format!("\"{step}\"")),
            "preedit được vẽ: {step}"
        );
    }
    assert!(h.app().changes.is_empty(), "preedit không phát on_change");
    h.ime_preedit("", None).type_text("Việt");
    assert_eq!(h.app().changes, ["Việt"]);
    h.ime_preedit("N", Some((1, 1)))
        .ime_preedit("", None)
        .type_text(" Nam");
    assert_eq!(value(&h), "Việt Nam");
    assert_eq!(h.app().changes, ["Việt", "Việt Nam"]);
    assert!(h.app().leaked.is_empty());
}

#[test]
fn preedit_is_underlined_and_caret_follows_the_preedit_cursor() {
    let mut h = focused(Form::with_value("ab"));
    h.ime_preedit("xyz", Some((1, 1)));
    let x = content_x(&h, &name());
    // Gạch chân dưới "xyz" (byte 2..5 của "abxyz"): 3 ký tự × 7 dp, dày 1 dp.
    assert!(dump(&h).contains(&format!("rect {:.2},", x + 2.0 * ADV)));
    assert!(dump(&h).contains("21.00x1.00"));
    // Con trỏ của IME ở sau "x" của preedit: byte 3 của chuỗi hiển thị.
    assert_eq!(ime(&h).origin.x, x + 3.0 * ADV);
}

/// Codex u8b-r6 #1: chuỗi đã chốt là một dấu tổ hợp U+0301, con trỏ ở byte 0, preedit `a`: chữ đã vẽ `a\u{301}` là
/// **một** grapheme (ranh giới 0 và 3), biên preedit (byte 1) nằm giữa nó. Gạch chân phủ trọn grapheme đó (2 ký tự ×
/// 7 dp, không rộng 0) và con trỏ IME ở cuối preedit là cuối grapheme (không nằm trước `a`). Con trỏ IME ở đầu preedit
/// là đầu grapheme.
#[test]
fn a_preedit_merged_with_a_committed_combining_mark_underlines_the_whole_grapheme() {
    let mut h = focused(Form::with_value("\u{0301}"));
    named(&mut h, NamedKey::Home, false, false);
    h.ime_preedit("a", Some((1, 1)));
    let x = content_x(&h, &name());
    let d = dump(&h);
    assert!(d.contains(&format!("rect {x:.2},")), "{d}");
    assert!(
        d.contains("14.00x1.00"),
        "gạch chân rộng trọn grapheme: {d}"
    );
    assert_eq!(
        ime(&h).origin.x,
        x + 2.0 * ADV,
        "con trỏ IME ở cuối preedit"
    );
    h.ime_preedit("a", Some((0, 0)));
    assert_eq!(ime(&h).origin.x, x, "con trỏ IME ở đầu preedit");
    assert_eq!(value(&h), "\u{0301}", "preedit không đổi chuỗi đã chốt");
}

#[test]
fn key_text_alone_is_never_inserted() {
    let mut h = focused(Form::default());
    h.send(
        PlatformEvent::key(
            Key::Character("q".into()),
            ButtonState::Pressed,
            false,
            Modifiers::default(),
        )
        .with_text("q"),
    );
    assert_eq!(value(&h), "", "chỉ TextInput chèn chữ");
    assert!(h.app().changes.is_empty());
}

#[test]
fn ime_disabled_and_empty_preedit_clear_the_preedit_without_on_change() {
    let mut h = focused(Form::with_value("a"));
    h.ime_preedit("bc", Some((2, 2)));
    assert!(dump(&h).contains("\"abc\""));
    h.send(PlatformEvent::ImeDisabled);
    assert!(!dump(&h).contains("\"abc\""));
    assert!(dump(&h).contains("\"a\""));
    h.ime_preedit("d", None).ime_preedit("", None);
    assert!(dump(&h).contains("\"a\""));
    assert!(h.app().changes.is_empty());
}

#[test]
fn blur_commits_the_preedit_once() {
    let mut h = focused(Form::with_value("a"));
    h.ime_preedit("bc", Some((2, 2)));
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(ok_button()));
    assert_eq!(value(&h), "abc");
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(name()));
    assert_eq!(value(&h), "abc");
    assert_eq!(h.app().changes, ["abc"]);
}

/// Cửa sổ thu nhỏ (`Resized` có chiều bằng 0, như winit trên Windows) rồi mở lại ở cỡ cũ.
fn minimize_and_restore(h: &mut Harness<Form>, minimized: Size) {
    for size in [minimized, VIEWPORT] {
        h.send(PlatformEvent::Resized {
            size,
            scale_factor: 1.0,
        });
    }
}

/// Issue #65: vùng nhìn 0 từng làm mọi widget rỗng, nên khung lúc thu nhỏ bỏ focus và huỷ preedit.
#[test]
fn minimizing_the_window_keeps_the_focus_and_the_preedit() {
    for minimized in [
        Size::new(0.0, 0.0),
        Size::new(VIEWPORT.width, 0.0),
        Size::new(0.0, VIEWPORT.height),
    ] {
        let mut h = focused(Form::with_value("a"));
        h.ime_preedit("bc", Some((2, 2)));
        let before = dump(&h);
        assert!(before.contains("\"abc\""));
        minimize_and_restore(&mut h, minimized);
        assert_eq!(h.focused(), Some(name()), "{minimized:?}");
        assert_eq!(dump(&h), before, "{minimized:?}");
        h.ime_preedit("", None);
        h.type_text("d");
        assert_eq!(value(&h), "ad", "{minimized:?}");
    }
}

#[test]
fn minimizing_the_window_keeps_the_focus_inside_a_modal() {
    let mut h = with_modal(false);
    assert_eq!(h.focused(), Some(dlg()));
    minimize_and_restore(&mut h, Size::new(0.0, 0.0));
    assert_eq!(h.focused(), Some(dlg()));
}

/// Codex u8b-r4 #4: một lô `post` rời ô (`UiCx::blur`) rồi focus lại **cùng** ô. Preedit phải rời ô ngay lúc focus rời ô,
/// không đợi cuối lô (cuối lô chủ của con trỏ vẫn là ô đó nên `CaretBlink::sync` không thấy lần mất focus). Chữ dở được
/// chốt ở khung dựng lại ngay sau lô (`on_message` đã chạy).
#[test]
fn blurring_and_refocusing_the_same_input_in_one_batch_commits_the_preedit() {
    let mut h = focused(Form::with_value("a"));
    h.ime_preedit("bc", Some((2, 2)));
    assert!(dump(&h).contains("\"abc\""));
    h.post([Msg::Blur, Msg::FocusName]);
    assert_eq!(h.focused(), Some(name()), "cuối lô ô vẫn focus");
    assert_eq!(h.app().changes, ["abc"], "đã chốt dù ô lấy lại focus");
    // Phiên cũ kết thúc; chữ chốt sau đó chỉ được chèn (không còn preedit cũ che chỗ nào).
    h.send(PlatformEvent::ImeDisabled);
    h.type_text("x");
    assert_eq!(h.app().changes, ["abc", "abcx"]);
    // Đổi focus qua lại nhiều lần trong một lô: vẫn chốt đúng một lần.
    h.ime_preedit("yz", None);
    h.post([Msg::Blur, Msg::FocusName, Msg::Blur, Msg::FocusName]);
    assert_eq!(h.app().changes, ["abc", "abcx", "abcxyz"]);
    assert!(dump(&h).contains("\"abcxyz\""));
}

#[test]
fn app_echoing_the_same_value_does_not_loop() {
    let mut h = focused(Form::default());
    type_keys(&mut h, "ab");
    let views = h.view_count();
    let changes = h.app().changes.len();
    // Khung tiếp theo không có đầu vào: không phát gì nữa, không dựng lại view.
    h.render();
    h.render();
    assert_eq!(h.app().changes.len(), changes);
    assert_eq!(h.view_count(), views);
    // App tự đặt đúng giá trị đang có: không phát on_change.
    h.post([Msg::Set("ab".to_owned())]);
    assert_eq!(h.app().changes.len(), changes);
}

// ---------------------------------------------------------------------------------------------
// Grapheme, UTF-8
// ---------------------------------------------------------------------------------------------

#[test]
fn backspace_removes_exactly_one_grapheme_zwj_emoji_and_nfd() {
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let start = format!("Vie\u{0323}\u{0302}{family}");
    let mut h = focused(Form::with_value(&start));
    named(&mut h, NamedKey::Backspace, false, false);
    assert_eq!(value(&h), "Vie\u{0323}\u{0302}", "cả cụm ZWJ đi một lần");
    named(&mut h, NamedKey::Backspace, false, false);
    assert_eq!(value(&h), "Vi", "e + hai dấu tổ hợp (NFD) là một grapheme");
    named(&mut h, NamedKey::Backspace, false, false);
    assert_eq!(value(&h), "V");
}

#[test]
fn delete_and_arrows_step_over_whole_graphemes() {
    let mut h = focused(Form::with_value("a\u{0301}b"));
    named(&mut h, NamedKey::Home, false, false);
    named(&mut h, NamedKey::Delete, false, false);
    assert_eq!(value(&h), "b");
    let mut h = focused(Form::with_value("a\u{0301}b"));
    named(&mut h, NamedKey::Home, false, false);
    named(&mut h, NamedKey::ArrowRight, false, false);
    h.type_text("X");
    assert_eq!(
        value(&h),
        "a\u{0301}Xb",
        "không bao giờ chèn giữa một grapheme"
    );
}

#[test]
fn crlf_and_controls_in_a_commit_are_stripped() {
    let mut h = focused(Form::default());
    h.type_text("a\r\nb\tc");
    assert_eq!(value(&h), "abc");
    assert_eq!(h.app().changes, ["abc"]);
}

#[test]
fn key_repeat_follows_the_press_destination() {
    let mut h = focused(Form::with_value("abcd"));
    let m = Modifiers::default();
    let k = Key::Named(NamedKey::Backspace);
    h.send(PlatformEvent::key(
        k.clone(),
        ButtonState::Pressed,
        false,
        m,
    ));
    h.send(PlatformEvent::key(k.clone(), ButtonState::Pressed, true, m));
    h.send(PlatformEvent::key(k.clone(), ButtonState::Pressed, true, m));
    h.send(PlatformEvent::key(k, ButtonState::Released, false, m));
    assert_eq!(value(&h), "a");
}

// ---------------------------------------------------------------------------------------------
// Con trỏ, vùng chọn
// ---------------------------------------------------------------------------------------------

#[test]
fn ctrl_arrows_move_by_word_and_shift_extends_the_selection() {
    let mut h = focused(Form::with_value("xin chào bạn"));
    named(&mut h, NamedKey::ArrowLeft, true, false);
    h.type_text("_");
    assert_eq!(value(&h), "xin chào _bạn");
    named(&mut h, NamedKey::Home, false, false);
    named(&mut h, NamedKey::ArrowRight, true, false);
    h.type_text("|");
    // Quy ước Windows (U8a): Ctrl+→ dừng ở đầu từ kế tiếp.
    assert_eq!(value(&h), "xin |chào _bạn");
    named(&mut h, NamedKey::End, false, false);
    named(&mut h, NamedKey::ArrowLeft, true, true);
    assert!(
        dump(&h).contains(&format!("{:.2}x17.50", 4.0 * ADV)),
        "vùng chọn \"_bạn\" được tô"
    );
    h.type_text("X");
    assert_eq!(value(&h), "xin |chào X");
}

#[test]
fn ctrl_a_selects_everything_and_typing_replaces_it() {
    let mut h = focused(Form::with_value("cũ"));
    h.press("Ctrl+A");
    h.type_text("mới");
    assert_eq!(value(&h), "mới");
    assert_eq!(h.app().changes, ["mới"]);
}

#[test]
fn click_places_the_caret_and_drag_selects() {
    let mut h = harness(Form::with_value("abcdef"));
    let rect = h.rect_of(&name()).unwrap();
    let x = content_x(&h, &name());
    let y = rect.origin.y + rect.size.height / 2.0;
    h.click_at(Point::new(x + 2.0 * ADV + 1.0, y));
    assert_eq!(h.focused(), Some(name()));
    h.type_text("X");
    assert_eq!(value(&h), "abXcdef");
    // Kéo từ ranh giới 1 tới 4 rồi gõ: thay "bXc".
    h.advance(Duration::from_secs(1));
    h.hover(Point::new(x + ADV, y));
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: Point::new(x + ADV, y),
    });
    h.hover(Point::new(x + 4.0 * ADV - 1.0, y));
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Released,
        position: Point::new(x + 4.0 * ADV - 1.0, y),
    });
    h.type_text("Z");
    assert_eq!(value(&h), "aZdef");
}

/// ui#136: kéo chọn tiếp tục khi chuột ra khỏi cửa sổ; lần chạm bị huỷ giữ vùng đã chọn và thôi kéo.
#[test]
fn a_selection_drag_survives_leaving_the_window_and_a_cancelled_touch_ends_it() {
    let mut h = harness(Form::with_value("abcdef"));
    let rect = h.rect_of(&name()).unwrap();
    let x = content_x(&h, &name());
    let y = rect.origin.y + rect.size.height / 2.0;
    let button = |h: &mut Harness<Form>, state, position| {
        h.send(PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state,
            position,
        });
    };
    let start = Point::new(x + ADV, y);
    h.hover(start);
    button(&mut h, ButtonState::Pressed, start);
    h.send(PlatformEvent::PointerLeft);
    h.hover(Point::new(x + 4.0 * ADV - 1.0, -20.0));
    h.send(PlatformEvent::PointerLeft);
    button(&mut h, ButtonState::Released, start);
    h.hover(Point::new(x + 2.0 * ADV, y));
    h.type_text("Z");
    assert_eq!(value(&h), "aZef");
}

#[test]
fn shift_click_extends_the_selection_from_the_caret() {
    let mut h = focused(Form::with_value("abcdef"));
    named(&mut h, NamedKey::Home, false, false);
    let rect = h.rect_of(&name()).unwrap();
    let x = content_x(&h, &name());
    let y = rect.origin.y + rect.size.height / 2.0;
    h.send(PlatformEvent::ModifiersChanged(mods(false, true)));
    h.click_at(Point::new(x + 3.0 * ADV, y));
    h.send(PlatformEvent::ModifiersChanged(Modifiers::default()));
    h.type_text("-");
    assert_eq!(value(&h), "-def");
}

// ---------------------------------------------------------------------------------------------
// Vùng IME
// ---------------------------------------------------------------------------------------------

#[test]
fn ime_area_is_the_finite_caret_box_and_moves_with_the_caret() {
    let mut h = focused(Form::default());
    let x = content_x(&h, &name());
    let rect = h.rect_of(&name()).unwrap();
    assert_eq!(ime(&h).origin.x, x, "ô rỗng: con trỏ ở đầu vùng nội dung");
    type_keys(&mut h, "abc");
    let area = ime(&h);
    assert!(finite(area));
    assert_eq!(area.origin.x, x + 3.0 * ADV);
    assert_eq!(area.size, Size::new(1.0, 17.5));
    assert!(inside(area, rect));
    named(&mut h, NamedKey::ArrowLeft, false, false);
    assert_eq!(ime(&h).origin.x, x + 2.0 * ADV);
    // Đúng hộp con trỏ đã vẽ.
    assert!(dump(&h).contains(&format!("rect {:.2},", x + 2.0 * ADV)));
}

#[test]
fn horizontal_scroll_keeps_the_caret_and_the_ime_area_in_view() {
    let mut h = focused(Form {
        width: 80.0,
        ..Form::default()
    });
    let rect = h.rect_of(&name()).unwrap();
    let content = Rect::new(
        Point::new(rect.origin.x + 8.0, rect.origin.y),
        Size::new(rect.size.width - 16.0, rect.size.height),
    );
    type_keys(&mut h, "abcdefghijklmnopqrstuvwxyz");
    let area = ime(&h);
    assert!(
        finite(area) && inside(area, content),
        "{area:?} trong {content:?}"
    );
    assert!(
        area.origin.x + area.size.width >= content.origin.x + content.size.width - 1.0,
        "cuộn ít nhất: con trỏ sát mép phải"
    );
    named(&mut h, NamedKey::Home, false, false);
    assert_eq!(ime(&h).origin.x, content.origin.x, "Home cuộn về đầu");
    named(&mut h, NamedKey::End, false, false);
    assert!(inside(ime(&h), content));
}

#[test]
fn an_input_wider_than_the_window_keeps_the_ime_area_inside_the_window() {
    let mut h = focused(Form {
        width: 700.0,
        ..Form::default()
    });
    type_keys(&mut h, &"x".repeat(70));
    let window = Rect::new(Point::new(0.0, 0.0), VIEWPORT);
    let area = ime(&h);
    // Con trỏ ở 8 + 70 × 7 = 498 dp nếu ô thật sự rộng 700 (hoặc sát mép phải nếu layout kẹp ô vào cửa sổ rộng 400): vùng
    // IME luôn trong cửa sổ, sát mép phải.
    assert!(finite(area) && inside(area, window), "{area:?}");
    assert!(area.origin.x >= VIEWPORT.width - 16.0, "{area:?}");
}

/// Ô đặt sau `dx` dp bên phải gốc (hàng): viền thò vào cửa sổ nhưng vùng nội dung (đệm 8 dp) nằm ngoài. `scroll`: ô nằm
/// trong một `ScrollView` rộng 200 dp đặt ở chỗ đó (clip của tổ tiên là vùng nhìn của nó, cũng thò ra ngoài cửa sổ).
struct Offset {
    dx: f32,
    scroll: bool,
    value: String,
}

impl Ui for Offset {
    type Msg = String;

    fn update(&mut self, msg: String) {
        self.value = msg;
    }

    fn view(&self) -> Element<String> {
        let input = Element::text_input(TextInput::new(self.value.clone(), |s| s))
            .with_key("field")
            .width(Length::Fixed(150.0));
        let host = if self.scroll {
            Element::scroll_view(vec![input])
                .with_key("sv")
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(60.0))
        } else {
            input
        };
        Element::row(vec![
            Element::label("")
                .with_key("gap")
                .width(Length::Fixed(self.dx))
                .height(Length::Fixed(20.0)),
            host,
        ])
    }
}

/// Hồi quy r2: ô mà viền còn trong cửa sổ nhưng vùng nội dung nằm hẳn ngoài (bên phải): vùng IME vẫn hữu hạn và trong
/// cửa sổ, cả khi gõ, đang soạn và cuộn con trỏ; có và không có `ScrollView` tổ tiên.
#[test]
fn an_input_whose_content_is_outside_the_window_keeps_the_ime_area_inside_the_window() {
    let window = Rect::new(Point::new(0.0, 0.0), VIEWPORT);
    for scroll in [false, true] {
        for dx in [392.0, 395.0, 399.0] {
            let mut h = Harness::new(
                Offset {
                    dx,
                    scroll,
                    value: String::new(),
                },
                VIEWPORT,
            );
            let id = if scroll {
                WidgetId::from_keys(["sv", "field"])
            } else {
                WidgetId::from_keys(["field"])
            };
            let rect = h.rect_of(&id).expect("ô có trong cây");
            assert!(
                rect.origin.x < VIEWPORT.width && rect.origin.x + 8.0 >= VIEWPORT.width,
                "tiền đề: viền trong cửa sổ, nội dung ngoài ({scroll}, {dx}): {rect:?}"
            );
            h.key(NamedKey::Tab);
            assert_eq!(h.focused(), Some(id.clone()), "viền còn thấy: focus được");
            let label = format!("scroll={scroll} dx={dx}");
            let area = h.host().ime_area().expect("đã báo vùng IME");
            assert!(finite(area) && inside(area, window), "{label}: {area:?}");
            h.type_text("xin chào");
            h.ime_preedit("Việt", Some((2, 2)));
            named_keys(&mut h);
            let area = h.host().ime_area().expect("đã báo vùng IME");
            assert!(finite(area) && inside(area, window), "{label}: {area:?}");
        }
    }
}

/// Đi con trỏ qua đầu và cuối (cuộn ngang) cho ô của `Offset`.
fn named_keys(h: &mut Harness<Offset>) {
    for k in [NamedKey::Home, NamedKey::End, NamedKey::ArrowLeft] {
        h.key(k);
    }
}

/// Ô nằm dưới vùng nhìn của một `ScrollView`.
struct Scrolled {
    value: String,
}

impl Ui for Scrolled {
    type Msg = String;

    fn update(&mut self, msg: String) {
        self.value = msg;
    }

    fn view(&self) -> Element<String> {
        let row = |i: usize| {
            Element::label(format!("dòng {i}"))
                .with_key(format!("r{i}"))
                .height(Length::Fixed(30.0))
        };
        // Ba dòng (90 dp), ô (90..122: thò 2 dp ra dưới vùng nhìn cao 120), rồi sáu dòng nữa.
        let mut rows: Vec<Element<String>> = (0..3).map(row).collect();
        rows.push(
            Element::text_input(TextInput::new(self.value.clone(), |s| s))
                .with_key("field")
                .width(Length::Fixed(150.0)),
        );
        rows.extend((3..9).map(row));
        Element::column(vec![
            Element::scroll_view(rows)
                .with_key("sv")
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(120.0)),
        ])
    }
}

#[test]
fn inside_a_scroll_view_focus_scrolls_the_input_into_view_and_the_ime_area_follows() {
    let mut h = Harness::new(
        Scrolled {
            value: "xin".to_owned(),
        },
        VIEWPORT,
    );
    let field = WidgetId::from_keys(["sv", "field"]);
    let viewport = h.rect_of(&WidgetId::from_keys(["sv"])).unwrap();
    assert!(
        !inside(h.rect_of(&field).unwrap(), viewport),
        "ô thò ra ngoài vùng nhìn"
    );
    // Focus bàn phím cuộn ô vào tầm nhìn.
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(field.clone()));
    let rect = h.rect_of(&field).unwrap();
    assert!(
        inside(rect, viewport),
        "Tab cuộn ô vào tầm nhìn: {rect:?} / {viewport:?}"
    );
    h.type_text(" chào");
    assert_eq!(h.app().value, "xin chào");
    let area = h.host().ime_area().unwrap();
    assert!(finite(area) && inside(area, viewport) && inside(area, rect));
    assert_eq!(area.origin.x, rect.origin.x + 8.0 + 8.0 * ADV);
    // Con lăn cuộn `ScrollView` cha khi ô đang focus: vùng IME đi theo ô, luôn hữu hạn và trong vùng nhìn, kể cả khi ô
    // bị cuộn khuất (hộp rỗng ở mép vùng thấy được).
    let inside_view = Point::new(viewport.origin.x + 20.0, viewport.origin.y + 20.0);
    for _ in 0..8 {
        h.scroll_at(inside_view, -1.0);
        let rect = h.rect_of(&field).unwrap();
        let area = h.host().ime_area().unwrap();
        assert!(
            finite(area) && inside(area, viewport),
            "{area:?} / {viewport:?}"
        );
        if inside(rect, viewport) {
            assert_eq!(area.origin.y, rect.origin.y + 7.0, "vùng IME theo ô");
        }
    }
    assert!(
        !inside(h.rect_of(&field).unwrap(), viewport),
        "đã cuộn ô ra khỏi vùng nhìn"
    );
    // Ô bị cuộn khuất hoàn toàn vẫn giữ focus (ui#86), nhưng con trỏ không thấy được thì không hẹn nhấp nháy.
    assert_eq!(h.focused(), Some(field));
    assert_eq!(h.host().pending_timers(), 0);
    for _ in 0..8 {
        h.scroll_at(inside_view, 1.0);
    }
    assert_eq!(h.host().pending_timers(), 1, "hiện lại: nhấp nháy tiếp");
}

/// ui#86: cuộn ô đang soạn ra khỏi vùng nhìn không ngắt phiên soạn, và chữ chốt lúc đó vẫn vào ô.
#[test]
fn scrolling_a_composing_input_out_of_view_keeps_the_composition() {
    let mut h = Harness::new(
        Scrolled {
            value: "xin".to_owned(),
        },
        VIEWPORT,
    );
    let field = WidgetId::from_keys(["sv", "field"]);
    let preedit = |h: &Harness<Scrolled>| {
        let edit = h.ui_app().runtime().state(&field).unwrap().edit.clone();
        edit.and_then(|edit| edit.preedit().map(|p| p.text.clone()))
    };
    h.key(NamedKey::Tab);
    h.ime_preedit("ch", Some((2, 2)));
    assert_eq!(preedit(&h).as_deref(), Some("ch"));
    h.scroll_at(Point::new(20.0, 20.0), -20.0);
    let viewport = h.rect_of(&WidgetId::from_keys(["sv"])).unwrap();
    let rect = h.rect_of(&field).unwrap();
    assert!(
        rect.origin.y + rect.size.height <= viewport.origin.y,
        "tiền đề: ô bị cắt hết"
    );
    assert_eq!(h.focused(), Some(field.clone()));
    assert_eq!(preedit(&h).as_deref(), Some("ch"));
    assert_eq!(h.app().value, "xin", "chưa chốt gì");
    h.ime_preedit("chà", Some((4, 4)));
    assert_eq!(preedit(&h).as_deref(), Some("chà"));
    h.ime_preedit("", None).type_text("chào");
    assert_eq!(h.app().value, "xinchào");
}

/// ui#95: gõ chữ, soạn IME hay dời con trỏ trong ô đã cuộn khuất thì ô được cuộn về; phím không đổi gì thì không.
#[test]
fn typing_into_a_scrolled_out_input_scrolls_it_back_into_view() {
    type Act = fn(&mut Harness<Scrolled>);
    let acts: [(&str, bool, Act); 4] = [
        ("chữ", true, |h| {
            h.type_text("!");
        }),
        ("preedit", true, |h| {
            h.ime_preedit("ch", Some((2, 2)));
        }),
        ("mũi tên", true, |h| {
            h.key(NamedKey::ArrowLeft);
        }),
        ("con trỏ đã ở cuối", false, |h| {
            h.key(NamedKey::End);
        }),
    ];
    for (name, returns, act) in acts {
        let mut h = Harness::new(
            Scrolled {
                value: "xin".to_owned(),
            },
            VIEWPORT,
        );
        let field = WidgetId::from_keys(["sv", "field"]);
        h.key(NamedKey::Tab);
        h.key(NamedKey::End);
        h.scroll_at(Point::new(20.0, 20.0), -20.0);
        let viewport = h.rect_of(&WidgetId::from_keys(["sv"])).unwrap();
        let bottom = |h: &Harness<Scrolled>| {
            let rect = h.rect_of(&field).unwrap();
            rect.origin.y + rect.size.height
        };
        assert!(bottom(&h) <= viewport.origin.y, "{name}: tiền đề: ô khuất");
        act(&mut h);
        assert_eq!(h.focused(), Some(field.clone()), "{name}");
        let back = inside(h.rect_of(&field).unwrap(), viewport);
        assert_eq!(back, returns, "{name}");
    }
}

/// `Scrolled` đang focus ô nhập (Tab), rồi con lăn đưa độ lệch của `ScrollView` tới `offset`; `redraw`: có vẽ khung đó không.
fn scrolled_to(offset: f32, redraw: bool) -> Harness<Scrolled> {
    let mut h = Harness::new(
        Scrolled {
            value: "xin".to_owned(),
        },
        VIEWPORT,
    );
    h.key(NamedKey::Tab);
    let wheel = PlatformEvent::Scroll {
        delta: ScrollDelta::Points {
            x: 0.0,
            y: sv_offset(&h) - offset,
        },
        position: Point::new(20.0, 20.0),
    };
    if redraw {
        h.send(wheel);
    } else {
        h.send_before_redraw(wheel);
    }
    assert_eq!(sv_offset(&h), offset, "tiền đề");
    h
}

fn sv_offset(h: &Harness<Scrolled>) -> f32 {
    let sv = WidgetId::from_keys(["sv"]);
    h.ui_app().runtime().scroll_offset(&sv).unwrap()
}

/// ui#100: ô (90..122 trong nội dung, dòng chữ từ 97) còn thấy một phần nhưng dòng con trỏ bị cắt: gõ thì cả ô được cuộn vào.
/// Dòng con trỏ còn thấy trọn thì không cuộn.
#[test]
fn typing_into_a_partly_visible_input_scrolls_only_when_the_caret_is_cut() {
    for (offset, scrolls) in [(110.0, true), (93.0, false)] {
        let mut h = scrolled_to(offset, true);
        h.type_text("!");
        assert_eq!(h.app().value, "xin!");
        let rect = h.rect_of(&WidgetId::from_keys(["sv", "field"])).unwrap();
        let viewport = h.rect_of(&WidgetId::from_keys(["sv"])).unwrap();
        assert_eq!(inside(rect, viewport), scrolls, "{offset}: {rect:?}");
        assert_eq!(sv_offset(&h) != offset, scrolls, "{offset}");
    }
}

/// ui#100: con lăn rồi phím trong cùng một khung (khung đã chốt còn thấy ô): thao tác sau thắng, ô được cuộn về. Phím rồi con
/// lăn thì con lăn thắng.
#[test]
fn a_key_after_a_wheel_in_the_same_frame_scrolls_the_input_back() {
    let field = WidgetId::from_keys(["sv", "field"]);
    let viewport = |h: &Harness<Scrolled>| h.rect_of(&WidgetId::from_keys(["sv"])).unwrap();
    let mut h = scrolled_to(182.0, false);
    h.type_text("!");
    assert!(inside(h.rect_of(&field).unwrap(), viewport(&h)));

    let mut h = scrolled_to(40.0, true);
    h.send_before_redraw(PlatformEvent::TextInput("!".to_owned()));
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: -142.0 },
        position: Point::new(20.0, 20.0),
    });
    assert_eq!(h.app().value, "xin!");
    assert_eq!(sv_offset(&h), 182.0, "con lăn đến sau thắng");
}

// ---------------------------------------------------------------------------------------------
// Nhấp nháy
// ---------------------------------------------------------------------------------------------

#[test]
fn blink_timer_runs_only_while_focused_and_the_window_is_focused() {
    let mut h = harness(Form::default());
    assert_eq!(h.host().pending_timers(), 0, "không focus: không hẹn");
    h.key(NamedKey::Tab);
    assert_eq!(h.host().pending_timers(), 1);
    h.window_focus(false);
    assert_eq!(h.host().pending_timers(), 0, "cửa sổ mất focus: huỷ hẹn");
    assert!(!dump(&h).contains(CARET));
    h.window_focus(true);
    assert_eq!(h.host().pending_timers(), 1);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(ok_button()));
    assert_eq!(h.host().pending_timers(), 0, "focus sang nút: huỷ hẹn");
    h.advance(blink() * 4);
    assert_eq!(h.host().pending_timers(), 0);
}

#[test]
fn blink_toggles_the_caret_without_rebuilding_the_view() {
    let mut h = focused(Form::with_value("ab"));
    assert!(dump(&h).contains(CARET));
    let views = h.view_count();
    for round in 0..6 {
        h.advance(blink());
        assert_eq!(
            dump(&h).contains(CARET),
            round % 2 == 1,
            "vòng {round}: hiện/ẩn luân phiên"
        );
        assert_eq!(h.host().pending_timers(), 1, "luôn đúng một hẹn");
    }
    assert_eq!(h.view_count(), views, "nhấp nháy chỉ vẽ lại");
}

#[test]
fn typing_restarts_the_blink_visible_and_never_leaks_timers() {
    let mut h = focused(Form::default());
    h.advance(blink());
    assert!(!dump(&h).contains(CARET));
    for c in ["a", "b", "c", "d"] {
        h.type_text(c);
        assert!(dump(&h).contains(CARET), "sửa chữ: con trỏ hiện lại ngay");
        assert_eq!(h.host().pending_timers(), 1);
        h.advance(blink() / 2);
    }
    named(&mut h, NamedKey::ArrowLeft, false, false);
    assert_eq!(h.host().pending_timers(), 1);
}

/// Codex u8b-r5 #3: theme đổi chu kỳ nhấp nháy từ một giá trị dương sang giá trị dương khác khi cùng ô giữ focus: hẹn
/// đang chờ theo chu kỳ cũ bị huỷ và hẹn lại theo chu kỳ mới (đồng hồ giả của `FakeHost`), luôn đúng một hẹn.
#[test]
fn a_theme_with_a_new_positive_blink_period_reschedules_the_pending_blink() {
    let (slow, fast) = (Duration::from_millis(800), Duration::from_millis(100));
    let mut h = focused(Form {
        value: "ab".to_owned(),
        blink: Some(slow),
        ..Form::default()
    });
    assert_eq!(h.host().pending_timers(), 1);
    assert!(dump(&h).contains(CARET));
    // Chậm → nhanh: sau một chu kỳ nhanh (trước hạn 800 ms của hẹn cũ) con trỏ đã đổi pha.
    h.app_mut().blink = Some(fast);
    h.render();
    assert_eq!(h.focused(), Some(name()));
    assert_eq!(h.host().pending_timers(), 1, "hẹn cũ đã huỷ: đúng một hẹn");
    h.advance(fast);
    assert!(!dump(&h).contains(CARET), "nhấp nháy theo chu kỳ mới");
    h.advance(fast);
    assert!(dump(&h).contains(CARET));
    assert_eq!(h.host().pending_timers(), 1);
    // Nhanh → chậm: hẹn 100 ms đang chờ bị thay; 200 ms sau vẫn chưa đổi pha, tới 800 ms mới đổi.
    h.app_mut().blink = Some(slow);
    h.render();
    assert_eq!(h.host().pending_timers(), 1);
    h.advance(fast * 2);
    assert!(dump(&h).contains(CARET), "chu kỳ chậm: chưa đổi pha");
    h.advance(slow - fast * 2);
    assert!(
        !dump(&h).contains(CARET),
        "đổi pha đúng hạn của chu kỳ chậm"
    );
    assert_eq!(h.host().pending_timers(), 1);
}

/// Codex u8b-r8 #1: con trỏ của ô nền đang ở pha ẩn thì app mở modal có ô nhập; modal đặt focus vào ô của nó ngay khi
/// khung được dựng. Pha nhấp nháy thuộc chủ (ô đang focus) nên được đồng bộ với chủ mới trước khi khung đó được dựng:
/// display list **đầu tiên** của modal (một `RedrawRequested`, không có khung nào sau nó) đã có con trỏ của ô trong modal.
#[test]
fn the_first_frame_of_a_modal_shows_its_caret_while_the_background_caret_is_hidden() {
    let mut h = focused(Form::with_value("ab"));
    h.advance(blink());
    assert!(!dump(&h).contains(CARET), "con trỏ ô nền đang ẩn");
    h.app_mut().modal = true;
    let draws = h.draw_count();
    h.send_before_redraw(PlatformEvent::RedrawRequested);
    assert_eq!(h.draw_count(), draws + 1, "đúng một khung");
    assert_eq!(h.focused(), Some(dlg()));
    assert_eq!(
        dump(&h).matches(CARET).count(),
        1,
        "khung đầu của modal vẽ con trỏ của ô trong modal"
    );
    assert_eq!(h.host().pending_timers(), 1, "một hẹn, của chủ mới");
    // Nhấp nháy của chủ mới bắt đầu từ pha hiện: một chu kỳ sau mới ẩn.
    h.advance(blink());
    assert!(!dump(&h).contains(CARET));
}

/// App một ô: ở lần nhấn phím đầu (`on_key`, **trước** khi Tab đặt focus và hẹn nhấp nháy được xin) hẹn một giờ của
/// chính nó, cùng hạn với hẹn nhấp nháy; khi giờ đó bắn thì bỏ focus. Ghi mọi `Timer` tới `on_platform_event`.
#[derive(Default)]
struct BlurOnTimer {
    own: Option<TimerId>,
    seen: Vec<TimerId>,
}

impl Ui for BlurOnTimer {
    type Msg = String;

    fn update(&mut self, _: String) {}

    fn on_key(&mut self, _: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        if self.own.is_none() {
            self.own = cx.set_timer_after(blink()).ok();
        }
        EventFlow::Continue
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        if let PlatformEvent::Timer(id) = event {
            self.seen.push(*id);
            if Some(*id) == self.own {
                cx.blur();
            }
        }
        EventFlow::Continue
    }

    fn view(&self) -> Element<String> {
        Element::stack(vec![
            Element::column(vec![
                Element::text_input(TextInput::new("ab", |s| s))
                    .with_key("in")
                    .width(Length::Fixed(WIDTH)),
            ])
            .with_key("main"),
        ])
    }
}

/// Codex u8b-r8 #2: hẹn của app và hẹn nhấp nháy đến hạn cùng lúc; như đường cửa sổ của engine, `Harness` lấy cả lô
/// khỏi hàng đợi rồi mới giao. Giờ của app (tạo trước) bỏ focus, nên lần đồng bộ cuối sự kiện đó xin huỷ hẹn nhấp nháy
/// và host trả `false` (đã bắn); sự kiện của hẹn đó tới ngay sau phải bị UI tiêu thụ, không tới app.
#[test]
fn a_blink_timer_fired_in_the_same_batch_as_a_blur_never_reaches_the_app() {
    let mut h = Harness::new(BlurOnTimer::default(), VIEWPORT);
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["main", "in"])));
    let own = h.app().own.expect("app đã hẹn giờ");
    assert_eq!(h.host().pending_timers(), 2, "giờ của app và hẹn nhấp nháy");
    h.advance(blink());
    assert_eq!(h.focused(), None, "giờ của app đã bỏ focus");
    assert_eq!(
        h.app().seen,
        vec![own],
        "chỉ giờ của app tới app; hẹn nhấp nháy đã huỷ bị tiêu thụ"
    );
    assert_eq!(h.host().pending_timers(), 0, "không còn nhấp nháy");
    // Ô nhận focus lại: nhấp nháy chạy như thường (hẹn cũ không ảnh hưởng hẹn mới).
    h.key(NamedKey::Tab);
    assert_eq!(h.host().pending_timers(), 1);
    assert_eq!(h.app().seen.len(), 1);
}

// ---------------------------------------------------------------------------------------------
// Enter, Esc, modal
// ---------------------------------------------------------------------------------------------

#[test]
fn enter_emits_on_submit_once_and_never_inserts() {
    let mut h = focused(Form {
        submit: true,
        value: "x".to_owned(),
        ..Form::default()
    });
    named(&mut h, NamedKey::Enter, false, false);
    assert_eq!(h.app().submits, 1);
    let k = Key::Named(NamedKey::Enter);
    h.send(PlatformEvent::key(
        k.clone(),
        ButtonState::Pressed,
        false,
        Modifiers::default(),
    ));
    h.send(PlatformEvent::key(
        k.clone(),
        ButtonState::Pressed,
        true,
        Modifiers::default(),
    ));
    h.send(PlatformEvent::key(
        k,
        ButtonState::Released,
        false,
        Modifiers::default(),
    ));
    assert_eq!(h.app().submits, 2, "lặp phím không gửi lại");
    assert_eq!(value(&h), "x");
    assert!(h.app().changes.is_empty());
    assert_eq!(h.app().oks, 0, "Enter không kích hoạt nút");
}

fn with_modal(cancel: bool) -> Harness<Form> {
    let mut h = harness(Form {
        dialog_cancel: cancel,
        ..Form::default()
    });
    h.post([Msg::Open]);
    h.click(&dlg());
    assert_eq!(h.focused(), Some(dlg()));
    h.advance(Duration::from_secs(1));
    h
}

#[test]
fn escape_in_a_modal_input_with_on_cancel_emits_on_cancel_and_keeps_the_modal() {
    let mut h = with_modal(true);
    named(&mut h, NamedKey::Escape, false, false);
    assert_eq!(h.app().cancels, 1);
    assert_eq!(h.app().dismisses, 0);
    assert!(h.app().modal);
}

#[test]
fn escape_in_a_modal_input_without_on_cancel_dismisses_the_modal() {
    let mut h = with_modal(false);
    named(&mut h, NamedKey::Escape, false, false);
    assert_eq!(h.app().cancels, 0);
    assert_eq!(h.app().dismisses, 1);
    assert!(!h.app().modal);
    assert_eq!(
        h.host().pending_timers(),
        0,
        "ô trong modal biến mất: huỷ hẹn"
    );
}

#[test]
fn a_modal_blocks_keys_ime_and_clicks_to_the_background_input() {
    // Không `on_dismiss`: bấm lên nền mờ không đóng modal (có thì modal đóng và ô nền nhận lại focus, đúng luật).
    let mut h = focused(Form {
        dismiss: false,
        ..Form::default()
    });
    h.type_text("a");
    h.post([Msg::Open]);
    // Modal mở: focus vào ô của modal; chữ, preedit, phím không tới ô nền.
    h.type_text("b").ime_preedit("c", None);
    named(&mut h, NamedKey::Backspace, false, false);
    assert_eq!(value(&h), "a");
    let rect = h.rect_of(&name()).unwrap();
    h.click_at(Point::new(rect.origin.x + 10.0, rect.origin.y + 10.0));
    h.type_text("d");
    assert!(h.app().modal);
    assert_eq!(value(&h), "a", "scrim che ô nền");
    assert_eq!(h.focused(), Some(dlg()));
    // "b" rồi Backspace (preedit "c" bị huỷ), rồi "d": tất cả ở ô của modal.
    assert_eq!(h.app().dialog_value, "d");
    // Ô trong modal nhận bình thường; vùng IME chuyển sang nó.
    h.click(&dlg());
    h.type_text("ok");
    assert_eq!(h.app().dialog_value, "dok");
    assert!(inside(ime(&h), h.rect_of(&dlg()).unwrap()));
    assert_eq!(h.app().changes, ["a"]);
}

// ---------------------------------------------------------------------------------------------
// Giá trị có điều khiển, max_len, vô hiệu
// ---------------------------------------------------------------------------------------------

#[test]
fn a_shorter_controlled_value_clamps_the_caret() {
    let mut h = focused(Form::default());
    type_keys(&mut h, "hello");
    h.post([Msg::Set("hi".to_owned())]);
    assert_eq!(ime(&h).origin.x, content_x(&h, &name()) + 2.0 * ADV);
    h.type_text("!");
    assert_eq!(value(&h), "hi!");
}

#[test]
fn an_app_rejecting_a_change_keeps_its_value_on_screen() {
    let mut h = focused(Form {
        accept: false,
        ..Form::default()
    });
    h.type_text("x");
    assert_eq!(h.app().changes, ["x"]);
    assert_eq!(value(&h), "");
    let d = dump(&h);
    assert!(!d.contains("\"x\""), "khung sau trở về giá trị của app");
    assert!(d.contains("\"Họ tên\""), "chữ gợi ý hiện lại");
}

#[test]
fn max_len_counts_graphemes_and_truncates_input() {
    let mut h = focused(Form {
        max_len: Some(3),
        ..Form::default()
    });
    h.type_text("e\u{0301}bcd");
    assert_eq!(value(&h), "e\u{0301}bc");
    h.type_text("z");
    assert_eq!(h.app().changes.len(), 1, "đầy: không đổi, không phát");
}

#[test]
fn a_disabled_input_takes_no_focus_input_or_timer() {
    let mut h = harness(Form {
        disabled: true,
        value: "x".to_owned(),
        ..Form::default()
    });
    h.click(&name());
    assert_ne!(h.focused(), Some(name()));
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(ok_button()), "Tab bỏ qua ô vô hiệu");
    h.type_text("y");
    assert_eq!(value(&h), "x");
    assert_eq!(h.host().pending_timers(), 0);
    assert!(!dump(&h).contains(CARET));
}

#[test]
fn tab_leaves_the_input_and_arrows_stay_in_it() {
    let mut h = focused(Form::with_value("ab"));
    named(&mut h, NamedKey::ArrowDown, false, false);
    named(&mut h, NamedKey::ArrowLeft, false, false);
    assert_eq!(h.focused(), Some(name()));
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(ok_button()));
}

/// Ô tìm kiếm phía trên một danh sách (bảng lệnh): giao nhau với U-LIST.
struct Palette {
    query: String,
    picked: Vec<String>,
}

impl Ui for Palette {
    type Msg = String;

    fn update(&mut self, msg: String) {
        match msg.strip_prefix("pick:") {
            Some(key) => self.picked.push(key.to_owned()),
            None => self.query = msg,
        }
    }

    fn view(&self) -> Element<String> {
        let items = ["a", "b", "c"]
            .into_iter()
            .map(|k| ListItem::new(k, format!("lệnh {k}"), format!("pick:{k}")))
            .collect();
        Element::column(vec![
            Element::text_input(TextInput::new(self.query.clone(), |s| s)).with_key("q"),
            Element::list(ListView::flat(items)).with_key("list"),
        ])
    }
}

#[test]
fn a_search_input_above_a_list_keeps_its_keys_and_tab_reaches_the_list() {
    let mut h = Harness::new(
        Palette {
            query: String::new(),
            picked: Vec::new(),
        },
        VIEWPORT,
    );
    let list = WidgetId::from_keys(["list"]);
    let active = |h: &Harness<Palette>| {
        h.ui_app()
            .runtime()
            .state(&list)
            .and_then(|s| s.active_item.as_ref())
            .map(|k| k.as_str().to_owned())
    };
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["q"])));
    h.type_text("lệ");
    let before = active(&h);
    // Mũi tên lên/xuống, Enter khi ô có focus: không tới danh sách.
    h.key(NamedKey::ArrowDown)
        .key(NamedKey::ArrowDown)
        .key(NamedKey::Enter);
    assert_eq!(active(&h), before);
    assert!(h.app().picked.is_empty());
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(list.clone()));
    // Danh sách có focus: chữ không vào ô, mũi tên dời mục hoạt động.
    h.type_text("x").key(NamedKey::ArrowDown);
    assert_eq!(h.app().query, "lệ");
    assert_ne!(active(&h), before);
    assert_eq!(h.host().pending_timers(), 0, "ô mất focus: hết nhấp nháy");
}

// ---------------------------------------------------------------------------------------------
// Khung đã vẽ chỉ được chốt cùng một lần vẽ thành công (Codex u8b-r4 #3)
// ---------------------------------------------------------------------------------------------

/// Danh sách có `depth` nhóm clip lồng nhau quanh một hình chữ nhật.
fn nested(depth: usize, area: Rect) -> DisplayList {
    let mut list = DisplayList::new();
    list.push_rect(RectPrimitive::new(area, Color::new(0.0, 0.0, 0.0, 1.0)));
    for _ in 0..depth {
        let group = ClipGroup::new(ClipShape::Rect(area), list).expect("clip");
        list = DisplayList::new();
        list.push_clip(group);
    }
    list
}

/// Ô `main/in` cạnh một canvas vẽ lỗi (clip lồng quá `MAX_CLIP_DEPTH`: `PaintError::Clip`) khi `broken`.
struct Broken {
    value: String,
    broken: bool,
}

impl Ui for Broken {
    type Msg = String;

    fn update(&mut self, s: String) {
        self.value = s;
    }

    fn view(&self) -> Element<String> {
        let broken = self.broken;
        let painter = move |p: &CanvasPaint<'_>| {
            if broken {
                nested(MAX_CLIP_DEPTH, p.rect)
            } else {
                DisplayList::new()
            }
        };
        Element::stack(vec![
            Element::column(vec![
                Element::text_input(TextInput::new(self.value.clone(), |s| s))
                    .with_key("in")
                    .width(Length::Fixed(WIDTH)),
                Element::canvas(Canvas::new(painter).paint_key(u64::from(broken)))
                    .with_key("bad")
                    .width(Length::Fixed(100.0))
                    .height(Length::Fixed(20.0)),
            ])
            .with_key("main"),
        ])
    }
}

/// Vẽ lỗi (danh sách rỗng gửi xuống host): khung của ô (dựng cho lần vẽ đó, theo chữ `abcdxyz` vắng mặt trên màn
/// hình) không được chốt; nhấn chuột không đặt con trỏ theo nó và vùng IME không theo nó. Hết lỗi thì khung mới được
/// chốt và mọi thứ theo khung đó.
#[test]
fn a_failed_paint_commits_no_text_frame_for_clicks_or_the_ime_area() {
    let input = WidgetId::from_keys(["main", "in"]);
    let mut h = Harness::new(
        Broken {
            value: "abcd".to_owned(),
            broken: false,
        },
        VIEWPORT,
    );
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(input.clone()));
    let x = content_x(&h, &input);
    let y = h.rect_of(&input).expect("ô").origin.y + 10.0;
    let good = h.host().ime_area().expect("vùng IME của khung tốt");
    assert_eq!(good.origin.x, x + 4.0 * ADV);
    let caret = |h: &Harness<Broken>| {
        let edit = h
            .ui_app()
            .runtime()
            .state(&input)
            .and_then(|s| s.edit.clone());
        let edit = edit.expect("state soạn thảo");
        (edit.text().to_owned(), edit.caret(), edit.selection())
    };

    // Chữ đổi cùng lúc canvas vẽ lỗi: khung `abcdxyz` không bao giờ tới màn hình.
    h.app_mut().broken = true;
    h.type_text("xyz");
    assert!(
        matches!(h.ui_app().last_error(), Some(UiError::Paint(_))),
        "{:?}",
        h.ui_app().last_error()
    );
    assert_eq!(
        h.presented().map(|l| l.iter().count()),
        Some(0),
        "danh sách rỗng"
    );
    assert_eq!(
        h.host().ime_area(),
        Some(good),
        "vùng IME không theo chữ chưa vẽ"
    );
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 7, 7..7));
    // Nhấn và kéo trên chỗ của ký tự 5 (chưa từng vẽ): không có khung đã chốt, bị bỏ.
    let at = |chars: f32| Point::new(x + chars * ADV + 1.0, y);
    h.send_before_redraw(PlatformEvent::PointerMoved { position: at(5.0) });
    h.send_before_redraw(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: at(5.0),
    });
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 7, 7..7), "nhấn bị bỏ");
    h.send_before_redraw(PlatformEvent::PointerMoved { position: at(2.0) });
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 7, 7..7), "kéo bị bỏ");
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Released,
        position: at(2.0),
    });
    assert!(matches!(h.ui_app().last_error(), Some(UiError::Paint(_))));
    assert_eq!(h.host().ime_area(), Some(good));

    // Hết lỗi: khung mới được chốt; vùng IME và nhấn theo nó.
    h.app_mut().broken = false;
    h.render();
    assert!(h.ui_app().last_error().is_none());
    assert_eq!(
        h.host().ime_area().expect("vùng IME").origin.x,
        x + 7.0 * ADV
    );
    h.click_at(at(5.0));
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 5, 5..5));
}

/// Codex u8b-r5 #1: lần nhấn tới khi lần vẽ cuối lỗi không đặt con trỏ (không có khung đã chốt), nên nó không cho kéo
/// chọn. Vẽ phục hồi **trong lúc vẫn giữ nút**, rồi rê: không được chọn từ điểm neo cũ (con trỏ 7 trước lần nhấn). Lần
/// nhấn kế tiếp đặt được con trỏ thì kéo chọn như thường.
#[test]
fn a_press_that_placed_no_caret_does_not_drag_select_after_the_paint_recovers() {
    let input = WidgetId::from_keys(["main", "in"]);
    let mut h = Harness::new(
        Broken {
            value: "abcd".to_owned(),
            broken: false,
        },
        VIEWPORT,
    );
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(input.clone()));
    let x = content_x(&h, &input);
    let y = h.rect_of(&input).expect("ô").origin.y + 10.0;
    let at = |chars: f32| Point::new(x + chars * ADV + 1.0, y);
    let caret = |h: &Harness<Broken>| {
        let edit = h
            .ui_app()
            .runtime()
            .state(&input)
            .and_then(|s| s.edit.clone());
        let edit = edit.expect("state soạn thảo");
        (edit.text().to_owned(), edit.caret(), edit.selection())
    };
    let button = |state: ButtonState, p: Point| PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position: p,
    };

    h.app_mut().broken = true;
    h.type_text("xyz");
    assert!(matches!(h.ui_app().last_error(), Some(UiError::Paint(_))));
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 7, 7..7));
    // Nhấn khi không có khung đã chốt: bị bỏ, nhưng ô vẫn giữ capture.
    h.send(PlatformEvent::PointerMoved { position: at(5.0) });
    h.send(button(ButtonState::Pressed, at(5.0)));
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 7, 7..7), "nhấn bị bỏ");
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&input));
    // Vẽ phục hồi khi vẫn giữ nút: có khung đã chốt mới.
    h.app_mut().broken = false;
    h.render();
    assert!(h.ui_app().last_error().is_none());
    assert_eq!(h.ui_app().runtime().capture().owner(), Some(&input));
    // Rê: lần nhấn đang giữ chưa đặt điểm neo nào, nên không chọn (trước đây: chọn 2..7 từ điểm neo cũ 7).
    h.send(PlatformEvent::PointerMoved { position: at(2.0) });
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 7, 7..7), "rê không chọn");
    h.send(button(ButtonState::Released, at(2.0)));
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 7, 7..7));

    // Lần nhấn kế tiếp trúng khung đã chốt: đặt con trỏ, rồi kéo chọn từ đó.
    h.send(PlatformEvent::PointerMoved { position: at(5.0) });
    h.send(button(ButtonState::Pressed, at(5.0)));
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 5, 5..5));
    h.send(PlatformEvent::PointerMoved { position: at(2.0) });
    assert_eq!(
        caret(&h),
        ("abcdxyz".to_owned(), 2, 2..5),
        "kéo chọn từ lần nhấn này"
    );
    h.send(button(ButtonState::Released, at(2.0)));
    assert_eq!(caret(&h), ("abcdxyz".to_owned(), 2, 2..5));
}

// ---------------------------------------------------------------------------------------------
// Hook đo con trỏ
// ---------------------------------------------------------------------------------------------

/// Bản đo con trỏ của host: 20 dp mỗi byte, đếm số lần gọi.
struct Wide(Arc<AtomicUsize>);

impl CaretMetrics for Wide {
    fn caret_positions(&mut self, _text: &str, _style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        self.0.fetch_add(1, Ordering::Relaxed);
        stops.iter().map(|&b| b as f32 * 20.0).collect()
    }
}

#[test]
fn the_host_caret_metrics_hook_drives_drawing_hit_testing_and_the_ime_area() {
    let calls = Arc::new(AtomicUsize::new(0));
    let mut h = Harness::builder(Form::with_value("abc"), VIEWPORT)
        .caret_metrics(Wide(calls.clone()))
        .start();
    h.key(NamedKey::Tab);
    let x = content_x(&h, &name());
    assert!(calls.load(Ordering::Relaxed) > 0);
    assert_eq!(ime(&h).origin.x, x + 60.0);
    let rect = h.rect_of(&name()).unwrap();
    h.click_at(Point::new(x + 21.0, rect.origin.y + 10.0));
    h.type_text("X");
    assert_eq!(value(&h), "aXbc", "hit-test dùng cùng bản đo");
}

/// Codex u8b-r6 #2: thay bản đo con trỏ của `FakeHost` **sau** khung đầu rồi vẽ lại cùng chữ, cùng kiểu chữ: thế hệ chữ
/// của host tăng nên bảng cũ (đo bằng bản đo cũ) không được dùng lại; vị trí con trỏ, vùng IME và hit-test theo bản đo
/// mới.
#[test]
fn replacing_the_host_caret_metrics_after_a_frame_remeasures_the_same_text() {
    let mut app = UiApp::new(Form::with_value("abc"));
    let mut host = FakeHost::new();
    let redraw = |app: &mut UiApp<Form>, host: &mut FakeHost, event: PlatformEvent| {
        app.handle(event, host);
        app.handle(PlatformEvent::RedrawRequested, host);
    };
    redraw(
        &mut app,
        &mut host,
        PlatformEvent::Resized {
            size: VIEWPORT,
            scale_factor: 1.0,
        },
    );
    let tab = |state| {
        PlatformEvent::key(
            Key::Named(NamedKey::Tab),
            state,
            false,
            Modifiers::default(),
        )
    };
    redraw(&mut app, &mut host, tab(ButtonState::Pressed));
    redraw(&mut app, &mut host, tab(ButtonState::Released));
    assert_eq!(app.runtime().focused(), Some(&name()));
    let x = app
        .layout()
        .get(&name())
        .expect("ô có trong cây")
        .content
        .origin
        .x;
    assert_eq!(host.ime_area().expect("vùng IME").origin.x, x + 3.0 * ADV);

    let calls = Arc::new(AtomicUsize::new(0));
    host.set_caret_metrics(Wide(calls.clone()));
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        1,
        "đo lại một lần bằng bản đo mới"
    );
    assert_eq!(host.ime_area().expect("vùng IME").origin.x, x + 60.0);
    // Hit-test theo bảng mới: 21 dp là gần ranh giới byte 1 (20 dp), không phải byte 3 (21 dp của bảng cũ).
    let rect = app.layout().get(&name()).unwrap().rect;
    let at = Point::new(x + 21.0, rect.origin.y + 10.0);
    for event in [
        PlatformEvent::PointerMoved { position: at },
        PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Pressed,
            position: at,
        },
        PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Released,
            position: at,
        },
        PlatformEvent::TextInput("X".to_owned()),
    ] {
        redraw(&mut app, &mut host, event);
    }
    assert_eq!(app.app().value, "aXbc");
}

// ---------------------------------------------------------------------------------------------
// Vẽ: viền, vòng focus, audit, golden
// ---------------------------------------------------------------------------------------------

#[test]
fn outline_contrast_is_at_least_3_to_1_and_focus_draws_the_2dp_ring() {
    for theme in [Theme::light(), Theme::dark()] {
        assert!(contrast_ratio(theme.colors.outline, theme.colors.surface) >= 3.0);
    }
    let h = focused(Form::default());
    let theme = Theme::light();
    let list = h.presented().unwrap();
    let ring = theme.colors.focus_ring;
    let width = theme.controls.focus_ring_width;
    assert!(
        primitives(list).iter().any(|p| matches!(
            p,
            Primitive::Rect(r) if r.border.is_some_and(|b| b.color == ring && b.width == width)
        )),
        "ô đang focus có vòng focus {width} dp"
    );
}

/// Mọi lệnh vẽ, kể cả trong nhóm clip (duyệt sâu).
fn primitives(list: &DisplayList) -> Vec<Primitive> {
    let mut out = Vec::new();
    for p in list.iter() {
        if let Primitive::Clip(group) = p {
            out.extend(primitives(group.content()));
        } else {
            out.push(p.clone());
        }
    }
    out
}

#[test]
fn audits_report_no_small_text_and_no_small_targets() {
    let mut h = focused(Form::with_value("Việt Nam"));
    h.type_text("!");
    assert!(audit_text_sizes(h.presented().unwrap(), 12.0).is_empty());
    assert!(audit_targets(h.ui_app(), &h.interactive_ids(), 24.0).is_empty());
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/text_input")
        .join(format!("{name}.txt"))
}

#[test]
fn golden_empty_with_placeholder() {
    let h = harness(Form::default());
    assert_golden(golden_path("empty_placeholder"), &dump(&h));
}

#[test]
fn golden_text_with_selection() {
    let mut h = focused(Form::with_value("xin chào bạn"));
    named(&mut h, NamedKey::ArrowLeft, true, true);
    assert_golden(golden_path("text_selection"), &dump(&h));
}

#[test]
fn golden_preedit_underlined() {
    let mut h = focused(Form::with_value("Việt "));
    h.ime_preedit("Nam", Some((3, 3)));
    assert_golden(golden_path("preedit_underlined"), &dump(&h));
}
