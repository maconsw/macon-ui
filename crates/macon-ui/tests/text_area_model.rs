//! Mô hình tham chiếu **độc lập** của `TextArea` (ngẫu nhiên, seed cố định) qua `UiApp` thật (`Harness`, đo giả 0,5 em,
//! đường đo mặc định `CachedMeasureCaret`): chữ là dãy grapheme của một bảng chữ nhỏ (tiếng Việt NFC và NFD, emoji ZWJ,
//! khoảng trắng, `\n`), bố cục dòng mềm (`Wrap::Anywhere` tham lam, hay `Wrap::None`) và mọi quy tắc con trỏ được viết
//! lại trên chỉ số grapheme, không gọi mã của crate. Mỗi bước so: chuỗi đã chốt, con trỏ, điểm neo, `on_change` (đúng một
//! lần khi và chỉ khi chuỗi đã chốt đổi), chữ đã vẽ (**đúng** các dòng có chữ của mô hình giao vùng nhìn ± 3 dòng đệm theo
//! độ lệch cuộn của ô, theo thứ tự và tung độ, so cả hai chiều), vùng IME (hoành độ và tung độ của con trỏ trên dòng của
//! mô hình, cả phía của chỗ ngắt mềm).
//!
//! Thao tác: gõ (có `\n`), Enter, Backspace, Delete, ←/→, ↑/↓ (cột mong muốn), Home/End (dòng hiển thị), Ctrl+Home/End,
//! PageUp/PageDown, có hay không Shift; nhấn chuột trên một dòng thấy được; gõ rồi nhấn **trước** khi vẽ lại (khung khác
//! state); preedit, chốt, huỷ; app đổi giá trị giữa chừng. Tài liệu được giữ ≤ 11 dòng hiển thị (ô 8 dòng + 3 dòng đệm)
//! nên mọi đoạn đều đã đo và chỉ số dòng toàn cục của mô hình trùng với của khung.

use std::time::Duration;

use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::text_area::{TextArea, Wrap};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};
const ADV: f32 = 7.0;
const LINE: f32 = 17.5;
/// Ô 8 dòng: tối đa 8 dòng thấy được + 3 dòng đệm đều được đo.
const MAX_LINES: usize = 11;
/// Số dòng đệm được vẽ ở mỗi phía của vùng nhìn (mục 3 của `changes/U-MULTILINE-EDITOR.md`).
const PAD: usize = 3;

/// Bảng chữ: mỗi phần tử là **một** grapheme, và không phần tử nào nhập với phần tử đứng trước hay sau.
const UNITS: &[&str] = &["a", "b", " ", "ệ", "e\u{301}", "👩\u{200d}💻", "đ", "\n"];

/// PRNG `SplitMix64`: xác định theo seed.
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

    fn units(&mut self, max: usize, newline: bool) -> Vec<&'static str> {
        let n = 1 + self.below(max);
        (0..n)
            .map(|_| {
                loop {
                    let u = UNITS[self.below(UNITS.len())];
                    if newline || u != "\n" {
                        break u;
                    }
                }
            })
            .collect()
    }
}

// ---------------------------------------------------------------------------------------------
// App thử
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Change(String),
    Set(String),
}

struct Doc {
    value: String,
    changes: Vec<String>,
    wrap: Wrap,
    width: f32,
}

impl Ui for Doc {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Change(s) => {
                self.changes.push(s.clone());
                self.value = s;
            }
            Msg::Set(s) => self.value = s,
        }
    }

    fn view(&self) -> Element<Msg> {
        Element::stack(vec![
            Element::column(vec![
                Element::text_area(
                    TextArea::new(self.value.clone(), Msg::Change)
                        .wrap(self.wrap)
                        .rows(8, 8),
                )
                .with_key("doc")
                .width(Length::Fixed(self.width)),
            ])
            .with_key("main"),
        ])
    }
}

fn doc() -> WidgetId {
    WidgetId::from_keys(["main", "doc"])
}

// ---------------------------------------------------------------------------------------------
// Mô hình
// ---------------------------------------------------------------------------------------------

/// Bề rộng của một grapheme: 7 dp mỗi ký tự (bản đo giả 0,5 em của chữ 14).
fn width_of(g: &str) -> f32 {
    g.chars().count() as f32 * ADV
}

/// Một dòng hiển thị: grapheme `start..end` của tài liệu, có ngắt mềm ở cuối không.
#[derive(Debug, Clone, Copy)]
struct Line {
    start: usize,
    end: usize,
    soft: bool,
}

/// Dòng hiển thị của dãy grapheme `g` với bề rộng ngắt `w` (`None`: không ngắt mềm).
fn layout(g: &[&str], w: Option<f32>) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut p = 0;
    loop {
        let end = (p..g.len()).find(|&i| g[i] == "\n").unwrap_or(g.len());
        let mut s = p;
        loop {
            let mut e = end;
            if let Some(w) = w {
                let total: f32 = g[s..end].iter().map(|x| width_of(x)).sum();
                if total > w {
                    // Dài nhất mà vừa, ít nhất một grapheme.
                    let mut acc = 0.0;
                    e = s;
                    while e < end && acc + width_of(g[e]) <= w {
                        acc += width_of(g[e]);
                        e += 1;
                    }
                    e = e.max(s + 1);
                }
            }
            if e < end {
                lines.push(Line {
                    start: s,
                    end: e,
                    soft: true,
                });
                s = e;
            } else {
                lines.push(Line {
                    start: s,
                    end,
                    soft: false,
                });
                break;
            }
        }
        if end == g.len() {
            return lines;
        }
        p = end + 1;
    }
}

fn x_between(g: &[&str], from: usize, to: usize) -> f32 {
    g[from..to].iter().map(|x| width_of(x)).sum()
}

/// Dòng và hoành độ của ranh giới `c`; tại chỗ ngắt mềm: dòng dưới, hay dòng trên nếu `upstream`.
fn locate(g: &[&str], lines: &[Line], c: usize, upstream: bool) -> (usize, f32) {
    for (k, l) in lines.iter().enumerate() {
        let owns = l.start <= c && c <= l.end;
        if !owns {
            continue;
        }
        // Cuối dòng mềm cũng là đầu dòng sau: thuộc dòng sau trừ khi upstream.
        if l.soft && c == l.end && !upstream {
            continue;
        }
        return (k, x_between(g, l.start, c));
    }
    unreachable!("ranh giới {c} ngoài mọi dòng")
}

/// Ranh giới gần hoành độ `x` nhất trên dòng `k` (cách đều: trước) và cờ upstream.
fn nearest_on(g: &[&str], lines: &[Line], k: usize, x: f32) -> (usize, bool) {
    let l = lines[k];
    let mut best = l.start;
    let mut best_d = f32::INFINITY;
    for c in l.start..=l.end {
        let d = (x_between(g, l.start, c) - x).abs();
        if d < best_d {
            best = c;
            best_d = d;
        }
    }
    (best, best == l.end && l.soft)
}

#[derive(Debug, Clone)]
struct Model {
    g: Vec<&'static str>,
    caret: usize,
    anchor: usize,
    /// Byte của con trỏ mà cột mong muốn và cờ upstream được ghi cho (như `AreaCaret`: hết hiệu lực khi con trỏ rời
    /// byte đó).
    at: usize,
    goal: Option<f32>,
    upstream: bool,
    preedit: Option<Vec<&'static str>>,
}

impl Model {
    fn text(&self) -> String {
        self.g.concat()
    }

    fn byte(&self, i: usize) -> usize {
        self.g[..i].iter().map(|x| x.len()).sum()
    }

    fn index_of_byte(&self, b: usize) -> usize {
        let mut acc = 0;
        for (i, x) in self.g.iter().enumerate() {
            if acc >= b {
                return i;
            }
            acc += x.len();
        }
        self.g.len()
    }

    fn sel(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }

    fn goal(&self) -> Option<f32> {
        self.goal.filter(|_| self.at == self.byte(self.caret))
    }

    fn up(&self) -> bool {
        self.upstream && self.at == self.byte(self.caret)
    }

    /// Đặt con trỏ: lệnh thường xoá cột mong muốn và cờ upstream.
    fn place(&mut self, c: usize, select: bool, goal: Option<f32>, upstream: bool) {
        self.caret = c;
        if !select {
            self.anchor = c;
        }
        self.at = self.byte(c);
        self.goal = goal;
        self.upstream = upstream;
    }

    /// Preedit đặt, chốt hay huỷ: như mọi lệnh không dọc, xoá cột mong muốn và cờ upstream (con trỏ đã chốt giữ nguyên).
    fn ime_touch(&mut self) {
        self.at = self.byte(self.caret);
        self.goal = None;
        self.upstream = false;
    }

    fn replace(&mut self, units: &[&'static str]) {
        let (s, e) = self.sel();
        self.g.splice(s..e, units.iter().copied());
        let c = s + units.len();
        self.place(c, false, None, false);
    }
}

// ---------------------------------------------------------------------------------------------
// Điều khiển
// ---------------------------------------------------------------------------------------------

#[allow(clippy::field_reassign_with_default)]
fn mods(ctrl: bool, shift: bool) -> Modifiers {
    let mut m = Modifiers::default();
    m.ctrl = ctrl;
    m.shift = shift;
    m
}

fn key(h: &mut Harness<Doc>, k: NamedKey, ctrl: bool, shift: bool) {
    let m = mods(ctrl, shift);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.send(PlatformEvent::key(Key::Named(k), state, false, m));
    }
}

fn state(h: &Harness<Doc>) -> (String, usize, usize) {
    let edit = h
        .ui_app()
        .runtime()
        .state(&doc())
        .and_then(|s| s.edit.clone())
        .expect("ô có state soạn thảo");
    let sel = edit.selection();
    let caret = edit.caret();
    let anchor = if caret == sel.start {
        sel.end
    } else {
        sel.start
    };
    (edit.text().to_owned(), caret, anchor)
}

fn scroll(h: &Harness<Doc>) -> (f32, f32) {
    let s = h.ui_app().runtime().state(&doc()).expect("state");
    (s.text_scroll_x, s.text_scroll_y)
}

/// Chữ đã vẽ theo thứ tự của danh sách: chuỗi và tung độ của mỗi `TextPrimitive`.
fn painted(h: &Harness<Doc>) -> Vec<(String, f32)> {
    fn walk(list: &DisplayList, out: &mut Vec<(String, f32)>) {
        for p in list.iter() {
            match p {
                Primitive::Text(t) => out.push((t.text.clone(), t.origin.y)),
                Primitive::Clip(group) => walk(group.content(), out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    walk(h.presented().expect("đã vẽ"), &mut out);
    out
}

/// Gốc vùng nội dung và cỡ của nó.
fn content(h: &Harness<Doc>) -> (f32, f32, f32, f32) {
    let r = h.rect_of(&doc()).expect("ô");
    (
        r.origin.x + 8.0,
        r.origin.y + 4.0,
        r.size.width - 16.0,
        r.size.height - 8.0,
    )
}

struct Case {
    h: Harness<Doc>,
    m: Model,
    wrap_w: Option<f32>,
    changes: usize,
    /// Chuỗi của lần `on_change` gần nhất.
    last_change: Option<String>,
    rng: Rng,
    log: Vec<String>,
}

impl Case {
    fn new(seed: u64) -> Self {
        let mut rng = Rng(seed);
        let wrap = if rng.chance(70) {
            Wrap::Anywhere
        } else {
            Wrap::None
        };
        let width = if rng.chance(50) { 200.0 } else { 100.0 };
        let mut m = Model {
            g: Vec::new(),
            caret: 0,
            anchor: 0,
            at: 0,
            goal: None,
            upstream: false,
            preedit: None,
        };
        let wrap_w = (wrap == Wrap::Anywhere).then_some(width - 16.0 - 1.0);
        let start = rng.units(12, true);
        if layout(&start, wrap_w).len() <= MAX_LINES {
            m.g = start;
        }
        let mut h = Harness::new(
            Doc {
                value: m.text(),
                changes: Vec::new(),
                wrap,
                width,
            },
            VIEWPORT,
        );
        h.key(NamedKey::Tab);
        assert_eq!(h.focused(), Some(doc()));
        // Focus bằng Tab: con trỏ ở cuối.
        let n = m.g.len();
        m.place(n, false, None, false);
        let first = format!(
            "seed {seed} wrap {wrap:?} width {width} value {:?}",
            m.text()
        );
        Self {
            h,
            m,
            wrap_w,
            changes: 0,
            last_change: None,
            rng,
            log: vec![first],
        }
    }

    fn lines(&self) -> Vec<Line> {
        layout(&self.m.g, self.wrap_w)
    }

    fn fits(&self, g: &[&str]) -> bool {
        layout(g, self.wrap_w).len() <= MAX_LINES
    }

    fn vertical(&mut self, delta: isize, select: bool) {
        let lines = self.lines();
        let (line, x) = locate(&self.m.g, &lines, self.m.caret, self.m.up());
        let goal = self.m.goal().unwrap_or(x);
        let target = line as isize + delta;
        let (c, up) = if target < 0 {
            (0, false)
        } else if target as usize >= lines.len() {
            (self.m.g.len(), false)
        } else {
            nearest_on(&self.m.g, &lines, target as usize, goal)
        };
        self.m.place(c, select, Some(goal), up);
    }

    fn step(&mut self) {
        let before = self.m.text();
        if self.m.preedit.is_some() {
            self.ime_step();
        } else {
            self.edit_step();
        }
        let after = self.m.text();
        if after != before && !self.log.last().is_some_and(|l| l.starts_with("app")) {
            self.changes += 1;
            self.last_change = Some(after);
        }
        self.check();
    }

    fn ime_step(&mut self) {
        match self.rng.below(4) {
            0 | 1 => {
                let units = self.rng.units(4, false);
                self.log.push(format!("preedit {:?}", units.concat()));
                self.h.ime_preedit(&units.concat(), None);
                self.m.preedit = Some(units);
                self.m.ime_touch();
            }
            2 => {
                let units = self.m.preedit.take().expect("preedit");
                let mut g = self.m.g.clone();
                let (s, e) = self.m.sel();
                g.splice(s..e, units.iter().copied());
                self.log.push(format!("commit {:?}", units.concat()));
                if self.fits(&g) {
                    self.h.type_text(&units.concat());
                    self.m.replace(&units);
                } else {
                    self.h.send(PlatformEvent::ImeDisabled);
                    self.m.ime_touch();
                }
            }
            _ => {
                self.log.push("ime off".to_owned());
                self.h.send(PlatformEvent::ImeDisabled);
                self.m.preedit = None;
                self.m.ime_touch();
            }
        }
    }

    fn edit_step(&mut self) {
        let shift = self.rng.chance(30);
        let n = self.m.g.len();
        match self.rng.below(17) {
            0 | 1 => {
                let units = self.rng.units(3, true);
                let mut g = self.m.g.clone();
                let (s, e) = self.m.sel();
                g.splice(s..e, units.iter().copied());
                if self.fits(&g) {
                    self.log.push(format!("type {:?}", units.concat()));
                    self.h.type_text(&units.concat());
                    self.m.replace(&units);
                }
            }
            2 => {
                let mut g = self.m.g.clone();
                let (s, e) = self.m.sel();
                g.splice(s..e, ["\n"]);
                if self.fits(&g) {
                    self.log.push("enter".to_owned());
                    key(&mut self.h, NamedKey::Enter, false, false);
                    self.m.replace(&["\n"]);
                }
            }
            3 => {
                self.log.push("backspace".to_owned());
                key(&mut self.h, NamedKey::Backspace, false, false);
                let (s, e) = self.m.sel();
                if s < e {
                    self.m.replace(&[]);
                } else if s > 0 {
                    self.m.g.remove(s - 1);
                    self.m.place(s - 1, false, None, false);
                } else {
                    self.m.place(0, false, None, false);
                }
            }
            4 => {
                self.log.push("delete".to_owned());
                key(&mut self.h, NamedKey::Delete, false, false);
                let (s, e) = self.m.sel();
                if s < e {
                    self.m.replace(&[]);
                } else {
                    if s < n {
                        self.m.g.remove(s);
                    }
                    self.m.place(s, false, None, false);
                }
            }
            5 | 6 => {
                let left = self.rng.chance(50);
                self.log.push(format!(
                    "{} shift={shift}",
                    if left { "left" } else { "right" }
                ));
                key(
                    &mut self.h,
                    if left {
                        NamedKey::ArrowLeft
                    } else {
                        NamedKey::ArrowRight
                    },
                    false,
                    shift,
                );
                let (s, e) = self.m.sel();
                let c = self.m.caret;
                let to = match (left, shift || s == e) {
                    (true, false) => s,
                    (false, false) => e,
                    (true, true) => c.saturating_sub(1),
                    (false, true) => (c + 1).min(n),
                };
                self.m.place(to, shift, None, false);
            }
            7..=9 => {
                let up = self.rng.chance(50);
                self.log
                    .push(format!("{} shift={shift}", if up { "up" } else { "down" }));
                key(
                    &mut self.h,
                    if up {
                        NamedKey::ArrowUp
                    } else {
                        NamedKey::ArrowDown
                    },
                    false,
                    shift,
                );
                self.vertical(if up { -1 } else { 1 }, shift);
            }
            10 => {
                let up = self.rng.chance(50);
                self.log.push(format!(
                    "page {} shift={shift}",
                    if up { "up" } else { "down" }
                ));
                key(
                    &mut self.h,
                    if up {
                        NamedKey::PageUp
                    } else {
                        NamedKey::PageDown
                    },
                    false,
                    shift,
                );
                let page = ((content(&self.h).3 / LINE).floor() as isize).max(1);
                self.vertical(if up { -page } else { page }, shift);
            }
            11 => {
                let home = self.rng.chance(50);
                self.log.push(format!(
                    "{} shift={shift}",
                    if home { "home" } else { "end" }
                ));
                key(
                    &mut self.h,
                    if home { NamedKey::Home } else { NamedKey::End },
                    false,
                    shift,
                );
                let lines = self.lines();
                let (k, _) = locate(&self.m.g, &lines, self.m.caret, self.m.up());
                let l = lines[k];
                if home {
                    self.m.place(l.start, shift, None, false);
                } else {
                    self.m.place(l.end, shift, None, l.soft);
                }
            }
            12 => {
                let home = self.rng.chance(50);
                self.log.push(format!(
                    "ctrl {} shift={shift}",
                    if home { "home" } else { "end" }
                ));
                key(
                    &mut self.h,
                    if home { NamedKey::Home } else { NamedKey::End },
                    true,
                    shift,
                );
                self.m.place(if home { 0 } else { n }, shift, None, false);
            }
            13 | 14 => self.press(),
            15 => self.stale_press(),
            _ => {
                if self.rng.chance(50) {
                    let units = self.rng.units(4, false);
                    self.log.push(format!("preedit {:?}", units.concat()));
                    self.h.ime_preedit(&units.concat(), None);
                    self.m.preedit = Some(units);
                    self.m.ime_touch();
                } else {
                    self.app_set();
                }
            }
        }
    }

    /// Điểm của một dòng thấy được `k` tại hoành độ `x` (từ đầu dòng), theo độ lệch cuộn hiện tại.
    fn point(&self, k: usize, x: f32) -> Point {
        let (cx, cy, _, _) = content(&self.h);
        let (sx, sy) = scroll(&self.h);
        Point::new(cx - sx + x, cy - sy + k as f32 * LINE + LINE / 2.0)
    }

    /// Một dòng thấy được trọn vẹn và một hoành độ ngẫu nhiên (cả ngoài hai đầu dòng).
    fn pick_target(&mut self, lines: &[Line]) -> Option<(usize, f32)> {
        let (_, _, cw, ch) = content(&self.h);
        let (sx, sy) = scroll(&self.h);
        let visible: Vec<usize> = (0..lines.len())
            .filter(|&k| {
                let top = k as f32 * LINE - sy;
                top >= 0.0 && top + LINE <= ch
            })
            .collect();
        if visible.is_empty() {
            return None;
        }
        let k = visible[self.rng.below(visible.len())];
        // Trong hộp của ô (cả phần đệm 8 dp hai bên), cả ngoài hai đầu dòng; hoành độ tính từ đầu dòng (đã cuộn ngang).
        let u = self.rng.below((cw + 12.0) as usize) as f32 - 6.0 + 0.25;
        Some((k, u + sx))
    }

    fn click_at(&mut self, p: Point, before_redraw: bool) {
        let send = |h: &mut Harness<Doc>, e: PlatformEvent| {
            if before_redraw {
                h.send_before_redraw(e);
            } else {
                h.send(e);
            }
        };
        send(&mut self.h, PlatformEvent::PointerMoved { position: p });
        send(
            &mut self.h,
            PlatformEvent::PointerButton {
                button: PointerButton::Primary,
                state: ButtonState::Pressed,
                position: p,
            },
        );
        self.h.send(PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state: ButtonState::Released,
            position: p,
        });
    }

    fn press(&mut self) {
        let lines = self.lines();
        let Some((k, x)) = self.pick_target(&lines) else {
            return;
        };
        self.log.push(format!("press line {k} x {x}"));
        self.h.advance(Duration::from_secs(1));
        let p = self.point(k, x);
        self.click_at(p, false);
        let (c, up) = nearest_on(&self.m.g, &lines, k, x);
        self.m.place(c, false, None, up);
    }

    /// Gõ rồi nhấn trước khi vẽ lại: lần nhấn trúng khung cũ, rồi đi qua lần sửa sang chuỗi hiện tại.
    fn stale_press(&mut self) {
        let units = self.rng.units(2, true);
        let mut g = self.m.g.clone();
        let (s, e) = self.m.sel();
        g.splice(s..e, units.iter().copied());
        if !self.fits(&g) {
            return;
        }
        let lines = self.lines();
        let Some((k, x)) = self.pick_target(&lines) else {
            return;
        };
        let p = self.point(k, x);
        self.log.push(format!(
            "stale type {:?} then press line {k} x {x}",
            units.concat()
        ));
        let (hit, up) = nearest_on(&self.m.g, &lines, k, x);
        let old = self.m.clone();
        self.h.advance(Duration::from_secs(1));
        self.h
            .send_before_redraw(PlatformEvent::TextInput(units.concat()));
        self.m.replace(&units);
        self.click_at(p, true);
        // Ánh xạ của lần sửa: trước hay đúng đầu vùng bị thay: giữ; sau cuối: dịch; trong vùng: về đầu.
        let b = old.byte(hit);
        let (bs, be) = (old.byte(s), old.byte(e));
        let len: usize = units.iter().map(|u| u.len()).sum();
        let mapped = if b <= bs {
            b
        } else if b >= be {
            b - (be - bs) + len
        } else {
            bs
        };
        let c = self.m.index_of_byte(mapped);
        self.m.place(c, false, None, up);
    }

    fn app_set(&mut self) {
        let units = self.rng.units(10, true);
        if !self.fits(&units) {
            return;
        }
        let text: String = units.concat();
        self.log.push(format!("app set {text:?}"));
        self.h.post([Msg::Set(text.clone())]);
        let old_caret = self.m.byte(self.m.caret);
        let old_anchor = self.m.byte(self.m.anchor);
        let floor = |g: &[&str], b: usize| {
            let mut acc = 0;
            let mut i = 0;
            while i < g.len() && acc + g[i].len() <= b {
                acc += g[i].len();
                i += 1;
            }
            i
        };
        if text != self.m.text() {
            // Con trỏ và điểm neo lùi về ranh giới; cột mong muốn và phía còn hiệu lực khi byte con trỏ không đổi.
            self.m.g = units;
            self.m.caret = floor(&self.m.g, old_caret);
            self.m.anchor = floor(&self.m.g, old_anchor);
        }
    }

    fn check(&self) {
        let ctx = || self.log.join("\n");
        let (text, caret, anchor) = state(&self.h);
        assert_eq!(text, self.m.text(), "chuỗi\n{}", ctx());
        assert_eq!(
            (caret, anchor),
            (self.m.byte(self.m.caret), self.m.byte(self.m.anchor)),
            "con trỏ, điểm neo\n{}",
            ctx()
        );
        assert_eq!(self.h.app().value, text, "giá trị của app\n{}", ctx());
        assert_eq!(
            self.h.app().changes.len(),
            self.changes,
            "số on_change\n{}",
            ctx()
        );
        assert_eq!(
            self.h.app().changes.last(),
            self.last_change.as_ref(),
            "on_change gần nhất\n{}",
            ctx()
        );
        // Chữ hiển thị (có preedit) và bố cục của nó.
        let (s, e) = self.m.sel();
        let mut shown = self.m.g.clone();
        let caret_d = match &self.m.preedit {
            Some(p) => {
                shown.splice(s..e, p.iter().copied());
                s + p.len()
            }
            None => self.m.caret,
        };
        let lines = layout(&shown, self.wrap_w);
        let texts: Vec<String> = lines
            .iter()
            .map(|l| shown[l.start..l.end].concat())
            .collect();
        // Chữ đã vẽ: **đúng** các dòng giao vùng nhìn ± đệm theo độ lệch cuộn của ô (mọi dòng có chữ, theo thứ tự, mỗi dòng
        // ở tung độ của nó; dòng rỗng không có chữ để vẽ, nên tài liệu rỗng không vẽ gì), so cả hai chiều.
        let (cx, cy, _, ch) = content(&self.h);
        let (sx, sy) = scroll(&self.h);
        let lo = ((sy / LINE).floor() as usize).saturating_sub(PAD);
        let hi = (((sy + ch) / LINE).ceil() as usize + PAD).min(lines.len());
        let want: Vec<(String, f32)> = (lo..hi.max(lo))
            .filter(|&k| !texts[k].is_empty())
            .map(|k| (texts[k].clone(), (cy - sy + k as f32 * LINE).round()))
            .collect();
        let got = painted(&self.h);
        let same = got.len() == want.len()
            && got
                .iter()
                .zip(&want)
                .all(|((t, y), (wt, wy))| t == wt && (y - wy).abs() < 0.51);
        assert!(
            same,
            "chữ đã vẽ {got:?}, mô hình (dòng {lo}..{hi} của {texts:?}) {want:?}\n{}",
            ctx()
        );
        // Vùng IME: hộp con trỏ trên dòng của mô hình.
        let up = self.m.preedit.is_none() && self.m.up();
        let (k, x) = locate(&shown, &lines, caret_d, up);
        let area = self.h.host().ime_area().expect("vùng IME");
        let want_x = (cx - sx).round() + x;
        let want_y = (cy - sy + k as f32 * LINE).round();
        let clipped_top = want_y < cy - 1e-3;
        if !clipped_top {
            assert!(
                (area.origin.x - want_x).abs() < 0.51 && (area.origin.y - want_y).abs() < 0.51,
                "vùng IME {area:?}, mong đợi ({want_x}, {want_y}) dòng {k}\n{}",
                ctx()
            );
        }
    }
}

#[test]
fn text_area_matches_an_independent_model_on_random_sessions() {
    let mut steps = 0;
    for seed in 0..120 {
        let mut case = Case::new(0xA4EA_0000 + seed);
        case.check();
        for _ in 0..60 {
            case.step();
            steps += 1;
        }
    }
    assert_eq!(steps, 7200);
}
