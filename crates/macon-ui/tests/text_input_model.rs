//! Mô hình tham chiếu ngẫu nhiên của `TextInput` (U8b): chuỗi thao tác ngẫu nhiên (PRNG SplitMix64 tự viết, hạt cố
//! định) chạy trên `UiApp` thật (`Harness`) và trên một mô hình thuần dữ liệu viết tay (chuỗi theo **danh sách
//! grapheme**, con trỏ, điểm neo, preedit, focus, modal), so sau **mỗi** bước:
//!
//! - chuỗi đã chốt của app và số lần `on_change` (chỉ khi chuỗi đã chốt đổi; preedit, di chuyển, chọn, app tự đặt giá
//!   trị không phát);
//! - chữ đang vẽ (chuỗi có preedit chèn ở vùng chọn, hoặc chữ gợi ý);
//! - vùng IME báo cho host = hộp con trỏ (gốc vùng nội dung + 7 dp × số ký tự trước con trỏ hiển thị) khi ô đang focus;
//! - đầu vào có đích là một ô nhập không bao giờ tới `on_platform_event`.
//!
//! Thao tác: gõ phím (`Key{text}` + `TextInput` + nhả), chữ độc lập (IME chốt), preedit có/không con trỏ, huỷ preedit
//! (rỗng, `ImeDisabled`), Backspace, Delete, ←/→/Home/End (± Shift), Ctrl+A, app đổi giá trị giữa chừng, rời ô (Tab)
//! và quay lại (Shift+Tab), mở modal (gõ, preedit, phím khi modal mở không được đụng tới ô nền) và đóng bằng Esc.
//!
//! Bảng chữ là các grapheme ghép sẵn, không bao giờ nhập với nhau (chữ ASCII, chữ Việt dựng sẵn NFC, `e` + dấu sắc tổ
//! hợp NFD, emoji, cụm emoji ZWJ, khoảng trắng), nên mô hình đếm grapheme bằng danh sách mà không cần thư viện tách
//! grapheme của engine.

use std::time::Duration;

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{FixedAdvanceMeasure, LayoutInput, Length, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{EventFlow, Ui, UiRuntime};
use macon_ui::testing::{Harness, dump_display_list};
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::text_input::TextInput;

const SEED: u64 = 0x7465_7874_696e_7075; // "textinpu"
const SCENARIOS: u64 = 160;
const STEPS: usize = 60;
/// Ô rộng 400: vùng nội dung 384 dp ≈ 54 ký tự; mô hình giữ chuỗi hiển thị ≤ 40 ký tự nên không bao giờ cuộn ngang.
const WIDTH: f32 = 400.0;
const MAX_CHARS: usize = 40;
const ADV: f32 = 7.0;
const PLACEHOLDER: &str = "gợi ý";

/// Bảng grapheme (mỗi phần tử đúng một grapheme, không nhập với phần tử kề).
const ALPHABET: [&str; 8] = [
    "a",
    "Z",
    "ệ",
    "e\u{0301}",
    "\u{1F44D}",
    "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
    " ",
    "đ",
];

struct SplitMix64(u64);

impl SplitMix64 {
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

    fn token(&mut self) -> &'static str {
        ALPHABET[self.below(ALPHABET.len())]
    }
}

// ---------------------------------------------------------------------------------------------
// App thật
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Change(String),
    Set(String),
    Open,
    Dialog(String),
    Dismiss,
}

#[derive(Default)]
struct App {
    value: String,
    changes: usize,
    modal: bool,
    dialog: String,
    leaked: usize,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Change(s) => {
                self.changes += 1;
                self.value = s;
            }
            Msg::Set(s) => self.value = s,
            Msg::Open => self.modal = true,
            Msg::Dialog(s) => self.dialog = s,
            Msg::Dismiss => self.modal = false,
        }
    }

    fn view(&self) -> Element<Msg> {
        let main = Element::column(vec![
            Element::text_input(
                TextInput::new(self.value.clone(), Msg::Change).placeholder(PLACEHOLDER),
            )
            .with_key("name")
            .width(Length::Fixed(WIDTH)),
            Element::button("OK", Msg::Dismiss).with_key("ok"),
        ])
        .with_key("main");
        let mut layers = vec![main];
        if self.modal {
            let body = Element::column(vec![
                Element::text_input(TextInput::new(self.dialog.clone(), Msg::Dialog))
                    .with_key("dlg"),
            ])
            .with_key("body");
            layers.push(
                Element::modal(
                    Modal::new(body)
                        .on_dismiss(Msg::Dismiss)
                        .width(Length::Fixed(200.0)),
                )
                .with_key("dialog"),
            );
        }
        Element::stack(layers)
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        // Rò: sự kiện bàn phím/IME mà đích là một ô nhập (focus có thể ở nút hay không ở đâu: khi đó app nhận là đúng).
        let to_input = cx.event_target().is_some_and(|id| {
            *id == name() || *id == WidgetId::from_keys(["dialog", "body", "dlg"])
        });
        if to_input
            && matches!(
                event,
                PlatformEvent::Key { .. }
                    | PlatformEvent::TextInput(_)
                    | PlatformEvent::ImePreedit { .. }
                    | PlatformEvent::ImeDisabled
            )
        {
            self.leaked += 1;
        }
        EventFlow::Continue
    }
}

fn name() -> WidgetId {
    WidgetId::from_keys(["main", "name"])
}

// ---------------------------------------------------------------------------------------------
// Mô hình
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct Model {
    /// Chuỗi đã chốt, theo grapheme.
    text: Vec<&'static str>,
    /// Con trỏ và điểm neo, theo **chỉ số grapheme**.
    caret: usize,
    anchor: usize,
    /// Preedit: chuỗi và con trỏ (chỉ số grapheme trong preedit; `None`: cuối preedit).
    preedit: Option<(Vec<&'static str>, Option<usize>)>,
    focused: bool,
    modal: bool,
    changes: usize,
}

impl Model {
    fn joined(gs: &[&str]) -> String {
        gs.concat()
    }

    fn sel(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    fn committed(&self) -> String {
        Self::joined(&self.text)
    }

    /// Chuỗi hiển thị và số ký tự (char) trước con trỏ hiển thị.
    fn shown(&self) -> (String, usize) {
        let chars = |gs: &[&str]| gs.iter().map(|g| g.chars().count()).sum::<usize>();
        match &self.preedit {
            None => (self.committed(), chars(&self.text[..self.caret])),
            Some((p, cursor)) => {
                let (s, e) = self.sel();
                let mut all = self.text[..s].to_vec();
                all.extend(p.iter());
                all.extend(self.text[e..].iter());
                let before = chars(&self.text[..s]) + chars(&p[..cursor.unwrap_or(p.len())]);
                (Self::joined(&all), before)
            }
        }
    }

    fn display_chars(&self) -> usize {
        self.shown().0.chars().count()
    }

    /// Ô nhận đầu vào: đang focus và không có modal.
    fn live(&self) -> bool {
        self.focused && !self.modal
    }

    fn insert(&mut self, gs: &[&'static str]) {
        self.preedit = None;
        let (s, e) = self.sel();
        let before = self.text.clone();
        self.text.splice(s..e, gs.iter().copied());
        self.caret = s + gs.len();
        self.anchor = self.caret;
        if self.text != before {
            self.changes += 1;
        }
    }

    /// Ô mất focus: chữ đang soạn được chốt vào nó.
    fn interrupt(&mut self) {
        if let Some((gs, _)) = self.preedit.take() {
            self.insert(&gs);
        }
    }

    fn delete(&mut self, forward: bool) {
        self.preedit = None;
        let (s, e) = self.sel();
        let range = if s != e {
            s..e
        } else if forward {
            s..(s + 1).min(self.text.len())
        } else {
            s.saturating_sub(1)..s
        };
        if !range.is_empty() {
            self.text.drain(range.clone());
            self.changes += 1;
        }
        self.caret = range.start;
        self.anchor = self.caret;
    }

    fn motion(&mut self, key: NamedKey, select: bool) {
        self.preedit = None;
        let (s, e) = self.sel();
        let to = match key {
            NamedKey::ArrowLeft if !select && s != e => s,
            NamedKey::ArrowRight if !select && s != e => e,
            NamedKey::ArrowLeft => self.caret.saturating_sub(1),
            NamedKey::ArrowRight => (self.caret + 1).min(self.text.len()),
            NamedKey::Home => 0,
            _ => self.text.len(),
        };
        self.caret = to;
        if !select {
            self.anchor = to;
        }
    }

    /// App đặt giá trị mới: con trỏ, điểm neo giữ **byte** rồi kẹp về ranh giới grapheme (sàn) của chuỗi mới; preedit
    /// giữ nguyên; không phát `on_change`.
    fn app_set(&mut self, gs: Vec<&'static str>) {
        if gs == self.text {
            return;
        }
        let byte_of = |text: &[&str], g: usize| text[..g].iter().map(|s| s.len()).sum::<usize>();
        let floor = |text: &[&str], byte: usize| {
            let mut acc = 0;
            let mut k = 0;
            for g in text {
                if acc + g.len() > byte {
                    break;
                }
                acc += g.len();
                k += 1;
            }
            k
        };
        let (cb, ab) = (
            byte_of(&self.text, self.caret),
            byte_of(&self.text, self.anchor),
        );
        self.caret = floor(&gs, cb);
        self.anchor = floor(&gs, ab);
        self.text = gs;
    }
}

// ---------------------------------------------------------------------------------------------
// Bước
// ---------------------------------------------------------------------------------------------

#[allow(clippy::field_reassign_with_default)]
fn mods(ctrl: bool, shift: bool) -> Modifiers {
    let mut m = Modifiers::default();
    m.ctrl = ctrl;
    m.shift = shift;
    m
}

fn key(h: &mut Harness<App>, k: Key, m: Modifiers, text: Option<&str>) {
    let mut press = PlatformEvent::key(k.clone(), ButtonState::Pressed, false, m);
    if let Some(t) = text {
        press = press.with_text(t);
    }
    h.send(press);
    if let Some(t) = text {
        h.send(PlatformEvent::TextInput(t.to_owned()));
    }
    h.send(PlatformEvent::key(k, ButtonState::Released, false, m));
}

fn named(h: &mut Harness<App>, k: NamedKey, ctrl: bool, shift: bool) {
    key(h, Key::Named(k), mods(ctrl, shift), None);
}

/// Chọn và chạy một bước ngẫu nhiên trên cả hai bên; trả mô tả bước.
fn step(rng: &mut SplitMix64, h: &mut Harness<App>, m: &mut Model) -> String {
    let room = m.display_chars() + 4 <= MAX_CHARS;
    match rng.below(17) {
        0 | 1 if room => {
            let g = rng.token();
            let first = g.chars().next().unwrap().to_string();
            // Phím ký tự sinh đúng grapheme (IME/bố cục có thể sinh nhiều char cho một phím).
            key(h, Key::Character(first), Modifiers::default(), Some(g));
            if m.live() {
                m.insert(&[g]);
            }
            format!("type {g:?}")
        }
        2 if room => {
            let gs = [rng.token(), rng.token()];
            h.send(PlatformEvent::ImeEnabled);
            h.type_text(&gs.concat());
            if m.live() {
                m.insert(&gs);
            }
            format!("commit {gs:?}")
        }
        3 | 4 if room => {
            let n = 1 + rng.below(3);
            let gs: Vec<&'static str> = (0..n).map(|_| rng.token()).collect();
            let cursor = (rng.below(2) == 0).then(|| rng.below(n + 1));
            let text = gs.concat();
            let byte = cursor.map(|c| gs[..c].concat().len());
            // Phiên soạn mới luôn mở bằng `ImeEnabled` (winit trên Windows).
            h.send(PlatformEvent::ImeEnabled);
            h.ime_preedit(&text, byte.map(|b| (b, b)));
            if m.live() {
                m.preedit = Some((gs.clone(), cursor));
            }
            format!("preedit {gs:?} {cursor:?}")
        }
        5 => {
            if rng.below(2) == 0 {
                h.ime_preedit("", None);
            } else {
                h.send(PlatformEvent::ImeDisabled);
            }
            if m.live() {
                m.preedit = None;
            }
            "clear preedit".to_owned()
        }
        6 => {
            named(h, NamedKey::Backspace, false, false);
            if m.live() {
                m.delete(false);
            }
            "backspace".to_owned()
        }
        7 => {
            named(h, NamedKey::Delete, false, false);
            if m.live() {
                m.delete(true);
            }
            "delete".to_owned()
        }
        8..=10 => {
            let k = [
                NamedKey::ArrowLeft,
                NamedKey::ArrowRight,
                NamedKey::Home,
                NamedKey::End,
            ][rng.below(4)];
            let shift = rng.below(2) == 0;
            named(h, k, false, shift);
            if m.live() {
                m.motion(k, shift);
            }
            format!("{k:?} shift={shift}")
        }
        11 => {
            key(h, Key::Character("a".into()), mods(true, false), None);
            if m.live() {
                m.preedit = None;
                m.anchor = 0;
                m.caret = m.text.len();
            }
            "ctrl+a".to_owned()
        }
        12 => {
            let n = rng.below(6);
            let gs: Vec<&'static str> = (0..n).map(|_| rng.token()).collect();
            h.post([Msg::Set(gs.concat())]);
            m.app_set(gs.clone());
            format!("app sets {gs:?}")
        }
        13 if !m.modal => {
            if m.focused {
                h.key(NamedKey::Tab);
            } else {
                // Focus ở nút (hay không ở đâu sau khi modal đóng): Shift+Tab tới ô sau nhiều nhất hai lần.
                for _ in 0..2 {
                    if h.focused() != Some(name()) {
                        h.press("Shift+Tab");
                    }
                }
            }
            let now = h.focused() == Some(name());
            assert_ne!(now, m.focused, "Tab/Shift+Tab đổi focus giữa ô và nút");
            if !now {
                m.interrupt();
            }
            m.focused = now;
            format!("focus -> {now}")
        }
        14 if !m.modal => {
            h.post([Msg::Open]);
            m.modal = true;
            let still = h.focused() == Some(name());
            if m.focused && !still {
                m.interrupt();
            }
            m.focused = still;
            "open modal".to_owned()
        }
        15 if m.modal => {
            named(h, NamedKey::Escape, false, false);
            assert!(!h.app().modal, "Esc đóng modal (on_dismiss)");
            m.modal = false;
            let now = h.focused() == Some(name());
            if m.focused && !now {
                m.interrupt();
            }
            m.focused = now;
            "close modal".to_owned()
        }
        _ => {
            h.advance(Duration::from_millis(400));
            "wait".to_owned()
        }
    }
}

/// Chữ và màu của mọi đoạn chữ, theo thứ tự vẽ (duyệt cả nhóm clip).
fn drawn_text(list: &DisplayList) -> Vec<(String, Color)> {
    let mut out = Vec::new();
    for p in list.iter() {
        match p {
            Primitive::Text(t) => out.push((t.text.clone(), t.color)),
            Primitive::Clip(group) => out.extend(drawn_text(group.content())),
            _ => {}
        }
    }
    out
}

/// Đường `paint` công khai (layout và runtime dựng mới từ chính cây của app, KHÔNG có state soạn thảo) vẽ cùng chữ và
/// cùng màu với đường `UiApp` mỗi khi không có preedit (preedit chỉ có ở state soạn thảo).
fn direct_paint_matches_uiapp(h: &Harness<App>, m: &Model, ctx: &dyn Fn() -> String) {
    // Preedit chỉ có ở state soạn thảo; khi modal mở, preedit của IME đi tới ô trong modal (mô hình chỉ theo dõi ô nền).
    if m.preedit.is_some() || m.modal {
        return;
    }
    let theme = macon_ui::themes::Theme::light();
    let root = h.app().view();
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("reconcile");
    let tree = layout(
        &root,
        &LayoutInput::new(Size::new(500.0, 300.0), 1.0, &theme),
        &mut FixedAdvanceMeasure::new(0.5),
        &runtime,
    )
    .expect("layout");
    let direct = paint(&root, &tree, &runtime, &PaintInput::new(&theme, 1.0)).expect("paint");
    assert_eq!(
        drawn_text(&direct),
        drawn_text(h.presented().expect("đã vẽ")),
        "paint công khai và UiApp phải vẽ cùng chữ; {}",
        ctx()
    );
}

fn check(h: &Harness<App>, m: &Model, trail: &[String]) {
    let ctx = || format!("sau: {:?}", &trail[trail.len().saturating_sub(8)..]);
    direct_paint_matches_uiapp(h, m, &ctx);
    assert_eq!(h.app().value, m.committed(), "chuỗi đã chốt; {}", ctx());
    assert_eq!(h.app().changes, m.changes, "số on_change; {}", ctx());
    assert_eq!(
        h.app().leaked,
        0,
        "đầu vào rò ra on_platform_event; {}",
        ctx()
    );
    let dump = dump_display_list(h.presented().expect("đã vẽ"));
    let (shown, before) = m.shown();
    let expected = if shown.is_empty() {
        PLACEHOLDER.to_owned()
    } else {
        shown
    };
    assert!(
        dump.contains(&format!("{expected:?}")),
        "chữ đang vẽ phải là {expected:?}; {}\n{dump}",
        ctx()
    );
    if m.live() {
        let rect = h.rect_of(&name()).unwrap();
        let area = h.host().ime_area().expect("ô đang focus: có vùng IME");
        assert_eq!(
            area.origin.x,
            rect.origin.x + 8.0 + ADV * before as f32,
            "vùng IME = hộp con trỏ; {}",
            ctx()
        );
        assert!(area.origin.x.is_finite() && area.size.height > 0.0);
    }
}

#[test]
fn random_sequences_match_the_reference_model() {
    let mut steps = 0usize;
    for scenario in 0..SCENARIOS {
        let mut rng = SplitMix64(SEED ^ scenario.wrapping_mul(0x2545_F491_4F6C_DD1D));
        let mut h = Harness::new(App::default(), Size::new(500.0, 300.0));
        let mut m = Model::default();
        let mut trail = Vec::new();
        h.key(NamedKey::Tab);
        m.focused = true;
        check(&h, &m, &trail);
        for _ in 0..STEPS {
            trail.push(step(&mut rng, &mut h, &mut m));
            check(&h, &m, &trail);
            steps += 1;
        }
    }
    assert_eq!(steps, SCENARIOS as usize * STEPS);
}

// ---------------------------------------------------------------------------------------------
// Ô ở sát hay ngoài cửa sổ (r2)
// ---------------------------------------------------------------------------------------------

/// Cây ngẫu nhiên: ô đặt lệch `(dx, dy)` trong một cửa sổ cỡ ngẫu nhiên, có hoặc không trong `ScrollView`. Nhiều ô
/// còn viền trong cửa sổ nhưng vùng nội dung nằm ngoài (hay không thấy được).
struct Placed {
    dx: f32,
    dy: f32,
    width: f32,
    scroll: bool,
    value: String,
}

impl Ui for Placed {
    type Msg = String;

    fn update(&mut self, msg: String) {
        self.value = msg;
    }

    fn view(&self) -> Element<String> {
        let input = Element::text_input(TextInput::new(self.value.clone(), |s| s))
            .with_key("field")
            .width(Length::Fixed(self.width));
        let host = if self.scroll {
            Element::scroll_view(vec![input])
                .with_key("sv")
                .width(Length::Fixed(self.width.min(220.0)))
                .height(Length::Fixed(60.0))
        } else {
            input
        };
        Element::column(vec![
            Element::label("")
                .with_key("top")
                .height(Length::Fixed(self.dy)),
            Element::row(vec![
                Element::label("")
                    .with_key("gap")
                    .width(Length::Fixed(self.dx))
                    .height(Length::Fixed(20.0)),
                host,
            ])
            .with_key("row"),
        ])
    }
}

#[test]
fn random_trees_with_inputs_beside_the_window_keep_the_ime_area_in_the_window() {
    let (mut focused_runs, mut outside_runs) = (0, 0);
    for scenario in 0..SCENARIOS {
        let mut rng = SplitMix64(SEED ^ 0xA5A5 ^ scenario.wrapping_mul(0x2545_F491_4F6C_DD1D));
        let window = Size::new(120.0 + rng.below(400) as f32, 80.0 + rng.below(200) as f32);
        let scroll = rng.below(2) == 0;
        // Một nửa số cây đặt ô sát mép phải cửa sổ (viền thò vào 1..16 dp); phần còn lại rải khắp.
        let dx = if rng.below(2) == 0 {
            window.width - 1.0 - rng.below(15) as f32
        } else {
            rng.below(window.width as usize + 40) as f32
        };
        let dy = rng.below(window.height as usize) as f32;
        let app = Placed {
            dx,
            dy,
            width: 40.0 + rng.below(360) as f32,
            scroll,
            value: String::new(),
        };
        let mut h = Harness::new(app, window);
        h.key(NamedKey::Tab);
        let id = if scroll {
            WidgetId::from_keys(["row", "sv", "field"])
        } else {
            WidgetId::from_keys(["row", "field"])
        };
        let rect = h.rect_of(&id).expect("ô có trong cây");
        let focus = h.focused() == Some(id.clone());
        outside_runs += usize::from(focus && rect.origin.x + 8.0 >= window.width);
        focused_runs += usize::from(focus);
        let window_rect = Rect::new(Point::new(0.0, 0.0), window);
        for _ in 0..40 {
            match rng.below(8) {
                0..=2 => {
                    h.type_text(rng.token());
                }
                3 => {
                    h.ime_preedit(rng.token(), None);
                }
                4 => {
                    h.ime_preedit("", None);
                }
                5 => {
                    h.key([NamedKey::Home, NamedKey::End, NamedKey::ArrowLeft][rng.below(3)]);
                }
                6 => {
                    h.key(NamedKey::Backspace);
                }
                _ => {
                    h.type_text(&"w".repeat(1 + rng.below(30)));
                }
            }
            if h.focused() != Some(id.clone()) {
                continue;
            }
            let area = h.host().ime_area().expect("ô đang focus: có vùng IME");
            let finite = [
                area.origin.x,
                area.origin.y,
                area.size.width,
                area.size.height,
            ]
            .iter()
            .all(|v| v.is_finite());
            let inside = area.origin.x >= -1e-3
                && area.origin.y >= -1e-3
                && area.origin.x + area.size.width <= window_rect.size.width + 1e-3
                && area.origin.y + area.size.height <= window_rect.size.height + 1e-3;
            assert!(
                finite && inside,
                "scenario {scenario}: dx={dx} dy={dy} scroll={scroll} cửa sổ {window:?}: {area:?}"
            );
        }
    }
    assert!(focused_runs > 20, "cây có ô focus được: {focused_runs}");
    assert!(
        outside_runs > 5,
        "cây có ô focus được mà nội dung ngoài cửa sổ: {outside_runs}"
    );
}
