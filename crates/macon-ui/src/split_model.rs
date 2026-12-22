//! Mô hình ngẫu nhiên của `split_pane` (U-SPLIT, bước 7); chỉ biên dịch khi test.
//!
//! Mỗi hạt chạy một dãy thao tác trên `Harness` (nhấn, rê, nhả, phím, dựng lại, thêm bớt ô, đổi cỡ cửa sổ, vô hiệu, modal, mất focus
//! cửa sổ) và so sau **mỗi** thao tác với một bản tham chiếu viết lại từ hợp đồng ở `crate::widgets::split`, bằng `f64` và không
//! dùng hàm nào của `layouts::split` hay `dispatch::split`:
//! - thông điệp phát ra (số lượng và cỡ);
//! - bề của mọi ô, và các ô cùng vạch phủ kín vùng chứa;
//! - `WidgetState::split_sizes` là `Some` khi và chỉ khi đang kéo và đã rê;
//! - rê không `live` không gọi `view`.
//!
//! Bảng ô phủ cuối mô hình buộc mỗi tình huống đáng kể xảy ra ít nhất một lần.

use crate::app::UiCx;
use crate::components::Element;
use crate::engine::geometry::{Point, Size};
use crate::engine::input::{ButtonState, NamedKey, PointerButton};
use crate::engine::platform::PlatformEvent;
use crate::id::{Key, WidgetId};
use crate::runtime::Ui;
use crate::testing::Harness;
use crate::widgets::modal::Modal;
use crate::widgets::split::{Pane, SplitAxis, SplitPane, splitter_key};

/// Bộ sinh số giả ngẫu nhiên xác định (xorshift64*).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() >> 33) as usize % n
    }

    fn chance(&mut self, percent: usize) -> bool {
        self.below(100) < percent
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Sized(Vec<f32>),
    Focus(usize),
    Tick,
}

#[derive(Debug, Clone, Copy)]
struct Slot {
    fixed: bool,
    size: f32,
    min: f32,
}

impl Slot {
    fn random(rng: &mut Rng) -> Self {
        Self {
            fixed: rng.chance(50),
            size: [0.0, 1.0, 2.0, 40.0, 90.0, 150.0, 300.0][rng.below(7)],
            min: [0.0, 20.0, 48.0][rng.below(3)],
        }
    }
}

struct App {
    axis: SplitAxis,
    slots: Vec<Slot>,
    live: bool,
    ignore: bool,
    disabled: bool,
    modal: bool,
    sent: Vec<Vec<f32>>,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Sized(sizes) = msg {
            if !self.ignore {
                for (slot, &size) in self.slots.iter_mut().zip(&sizes) {
                    slot.size = size;
                }
            }
            self.sent.push(sizes);
        }
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        if let Msg::Focus(divider) = msg {
            cx.focus(&splitter(divider));
        }
        self.update(msg);
    }

    fn view(&self) -> Element<Msg> {
        let panes = self.slots.iter().map(|slot| {
            let content = Element::stack(vec![]);
            let pane = if slot.fixed {
                Pane::fixed(content, slot.size)
            } else {
                Pane::fill(content, slot.size)
            };
            pane.min(slot.min)
        });
        let panes = panes.collect();
        let split = match self.axis {
            SplitAxis::Row => SplitPane::row(panes, Msg::Sized),
            SplitAxis::Column => SplitPane::column(panes, Msg::Sized),
        };
        let split = Element::split_pane(split.live(self.live));
        let mut layers = vec![split.with_key("split").disabled(self.disabled)];
        if self.modal {
            layers.push(Element::modal(Modal::new(Element::label("Hộp thoại"))));
        }
        Element::stack(layers)
    }
}

fn split_id() -> WidgetId {
    WidgetId::from_keys(["split"])
}

fn splitter(divider: usize) -> WidgetId {
    WidgetId::from_keys([Key::new("split"), splitter_key(divider)])
}

// ---------------------------------------------------------------------------------------------
// Bản tham chiếu
// ---------------------------------------------------------------------------------------------

const THICK: f64 = 8.0;
/// Hai cỡ gần hơn mức này là một (sai số `f32` của mã đang xét).
const SAME: f64 = 2e-3;

fn same(a: &[f64], b: &[f64]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a - b).abs() <= SAME)
}

/// Cỡ các ô theo hợp đồng: một cách chia đã hợp lệ thì giữ nguyên; ô cố định trước, ô co giãn chia phần còn lại theo trọng số và
/// không dưới `min`, không có trọng số dương nào thì ô cuối nhận phần còn lại; thiếu chỗ thì co từ ô cuối, xuống `min` rồi về 0.
fn divide(avail: f64, slots: &[(bool, f64, f64)]) -> Vec<f64> {
    let sum: f64 = slots.iter().map(|slot| slot.1).sum();
    if slots.iter().all(|slot| slot.1 >= slot.2 - SAME) && (sum - avail).abs() <= SAME {
        return slots.iter().map(|slot| slot.1).collect();
    }
    let mut sizes: Vec<f64> = slots
        .iter()
        .map(|&(fixed, size, min)| if fixed { size.max(min) } else { min })
        .collect();
    let mut open: Vec<usize> = (0..slots.len())
        .filter(|&i| !slots[i].0 && slots[i].1 > 0.0)
        .collect();
    if open.is_empty() {
        let rest = avail - sizes.iter().sum::<f64>();
        if let Some(last) = sizes.last_mut() {
            *last += rest.max(0.0);
        }
    }
    // Ô nào nhận phần nhỏ hơn `min` thì đứng ở `min` và rút khỏi lần chia.
    while !open.is_empty() {
        let taken: f64 = (0..slots.len())
            .filter(|i| !open.contains(i))
            .map(|i| sizes[i])
            .sum();
        let weights: f64 = open.iter().map(|&i| slots[i].1).sum();
        let share = |i: usize| (avail - taken).max(0.0) * slots[i].1 / weights;
        let short: Vec<usize> = open
            .iter()
            .copied()
            .filter(|&i| share(i) < slots[i].2)
            .collect();
        if short.is_empty() {
            for &i in &open {
                sizes[i] = share(i);
            }
            break;
        }
        open.retain(|i| !short.contains(i));
    }
    for floor in [true, false] {
        for i in (0..slots.len()).rev() {
            let over = sizes.iter().sum::<f64>() - avail;
            let least = if floor { slots[i].2 } else { 0.0 };
            sizes[i] -= over.min(sizes[i] - least).max(0.0);
        }
    }
    sizes
}

struct Drag {
    divider: usize,
    anchor: f64,
    base: Vec<f64>,
    sent: Vec<f64>,
    held: Option<Vec<f64>>,
}

/// Những tình huống mô hình phải chạm.
const CELLS: [&str; 14] = [
    "rê đổi cỡ",
    "rê dừng ở min",
    "nhả phát",
    "nhả không phát",
    "live phát khi rê",
    "app bỏ qua cỡ",
    "phím phát",
    "phím ở mép im lặng",
    "phím khi đang kéo",
    "đổi cỡ cửa sổ khi đang kéo",
    "dựng lại khi đang kéo",
    "huỷ vì đổi số ô",
    "huỷ vì vô hiệu hay modal",
    "huỷ vì mất focus cửa sổ",
];

struct Model {
    h: Harness<App>,
    /// Chiều dài cửa sổ dọc trục.
    length: f32,
    drag: Option<Drag>,
    expected: Vec<Vec<f64>>,
    hit: [bool; CELLS.len()],
}

impl Model {
    fn new(rng: &mut Rng) -> Self {
        let axis = if rng.chance(50) {
            SplitAxis::Row
        } else {
            SplitAxis::Column
        };
        let slots = (0..2 + rng.below(3)).map(|_| Slot::random(rng)).collect();
        let app = App {
            axis,
            slots,
            live: rng.chance(30),
            ignore: rng.chance(15),
            disabled: false,
            modal: false,
            sent: Vec::new(),
        };
        let length = 600.0;
        Self {
            h: Harness::new(app, window(axis, length)),
            length,
            drag: None,
            expected: Vec::new(),
            hit: [false; CELLS.len()],
        }
    }

    fn avail(&self) -> f64 {
        let dividers = self.h.app().slots.len() - 1;
        f64::from(self.length) - THICK * dividers as f64
    }

    /// Chia chỗ hiện có với cỡ thay bằng `sizes`.
    fn fit(&self, sizes: &[f64]) -> Vec<f64> {
        let slots = self.h.app().slots.iter().zip(sizes);
        let slots: Vec<_> = slots
            .map(|(slot, &size)| (slot.fixed, size, f64::from(slot.min)))
            .collect();
        divide(self.avail(), &slots)
    }

    /// Cỡ phải thấy: của lần kéo nếu đã rê, không thì của app.
    fn visible(&self) -> Vec<f64> {
        let app = self.h.app().slots.iter().map(|slot| f64::from(slot.size));
        let app: Vec<f64> = app.collect();
        let held = self.drag.as_ref().and_then(|drag| drag.held.as_ref());
        self.fit(held.unwrap_or(&app))
    }

    fn moved(&self, sizes: &[f64], divider: usize, first: f64) -> Vec<f64> {
        let slots = &self.h.app().slots;
        let (left, right) = (slots[divider].min, slots[divider + 1].min);
        let pair = sizes[divider] + sizes[divider + 1];
        let least = f64::from(left).min(pair);
        let most = (pair - f64::from(right)).max(least);
        let mut next = sizes.to_vec();
        let first = first.max(least).min(most);
        if (first - sizes[divider]).abs() <= SAME {
            return self.fit(sizes);
        }
        next[divider] = first;
        next[divider + 1] = pair - next[divider];
        self.fit(&next)
    }

    fn at(&self, along: f32) -> Point {
        match self.h.app().axis {
            SplitAxis::Row => Point::new(along, 50.0),
            SplitAxis::Column => Point::new(50.0, along),
        }
    }

    fn button(&mut self, state: ButtonState, along: f32) {
        let position = self.at(along);
        self.h.send(PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state,
            position,
        });
    }

    /// `(đầu, dài)` dọc trục của mỗi con của `split_pane`.
    fn spans(&self) -> Vec<(f32, f32)> {
        let nodes = self.h.layout().nodes();
        let split = nodes.iter().position(|node| node.tag == "split_pane");
        let kids = nodes.iter().filter(|node| node.parent == split);
        let row = self.h.app().axis == SplitAxis::Row;
        kids.map(|node| {
            let (origin, size) = (node.rect.origin, node.rect.size);
            if row {
                (origin.x, size.width)
            } else {
                (origin.y, size.height)
            }
        })
        .collect()
    }

    fn usable(&self) -> bool {
        !self.h.app().disabled && !self.h.app().modal
    }

    fn cancel(&mut self, cell: usize) {
        self.hit[cell] |= self.drag.take().is_some_and(|drag| drag.held.is_some());
    }

    fn press(&mut self, rng: &mut Rng) {
        let spans = self.spans();
        let child = rng.below(spans.len());
        let along = spans[child].0 + (spans[child].1 / 2.0).floor();
        // Nhấn vào giữa một ô cỡ 0 có thể trúng vạch kề: chỉ nhấn khi biết chắc trúng gì.
        if spans[child].1 < 1.0 {
            return self.tick();
        }
        self.drag = None;
        if child % 2 == 1 && self.usable() {
            let base = self.visible();
            self.drag = Some(Drag {
                divider: child / 2,
                anchor: f64::from(along),
                sent: base.clone(),
                base,
                held: None,
            });
        }
        self.button(ButtonState::Pressed, along);
    }

    /// Phần chung của rê và của vị trí nhả.
    fn follow(&mut self, along: f32) {
        let Some(mut drag) = self.drag.take() else {
            return;
        };
        let first = drag.base[drag.divider] + f64::from(along) - drag.anchor;
        let sizes = self.moved(&drag.base, drag.divider, first);
        self.hit[0] |= !same(&sizes, &drag.base);
        self.hit[1] |= (sizes[drag.divider] - first).abs() > 1.0;
        if self.h.app().live && !same(&sizes, &drag.sent) {
            self.hit[4] = true;
            self.expected.push(sizes.clone());
            drag.sent.clone_from(&sizes);
        }
        drag.held = Some(sizes);
        self.drag = Some(drag);
    }

    fn drag_to(&mut self, along: f32) {
        self.follow(along);
        // Sự kiện trước đã qua tay app (phím) thì khung kế gọi `view` dù không có lần rê: vẽ khung đó trước khi đếm.
        let steady = self.drag.is_some() && !self.h.app().live;
        if steady {
            self.h.render();
        }
        let position = self.at(along);
        let views = self.h.view_count();
        self.h.send(PlatformEvent::PointerMoved { position });
        if steady {
            assert_eq!(self.h.view_count(), views, "rê không được gọi view");
        }
    }

    fn release(&mut self, along: f32) {
        self.follow(along);
        if let Some(drag) = self.drag.take()
            && let Some(sizes) = drag.held
        {
            let news = !same(&sizes, &drag.sent);
            if news {
                self.hit[5] |= self.h.app().ignore;
                self.expected.push(sizes);
            }
            self.hit[if news { 2 } else { 3 }] = true;
        }
        self.button(ButtonState::Released, along);
    }

    fn key(&mut self, rng: &mut Rng) {
        let dividers = self.h.app().slots.len() - 1;
        if dividers == 0 {
            return self.tick();
        }
        let divider = rng.below(dividers);
        self.h.post([Msg::Focus(divider)]);
        let (back, forth) = match self.h.app().axis {
            SplitAxis::Row => (NamedKey::ArrowLeft, NamedKey::ArrowRight),
            SplitAxis::Column => (NamedKey::ArrowUp, NamedKey::ArrowDown),
        };
        let keys = [
            (back, -16.0),
            (forth, 16.0),
            (NamedKey::Home, -1e9),
            (NamedKey::End, 1e9),
        ];
        let (key, step) = keys[rng.below(keys.len())];
        let focused = self.h.focused() == Some(splitter(divider));
        assert_eq!(focused, self.usable(), "vạch focus được khi dùng được");
        if focused && self.drag.is_some() {
            self.hit[8] = true;
        } else if focused {
            let now = self.visible();
            let next = self.moved(&now, divider, now[divider] + step);
            if same(&now, &next) {
                self.hit[7] = true;
            } else {
                self.hit[6] = true;
                self.expected.push(next);
            }
        }
        self.h.key(key);
    }

    fn tick(&mut self) {
        self.h.post([Msg::Tick]);
    }

    fn resize(&mut self, length: f32) {
        self.length = length;
        let size = window(self.h.app().axis, length);
        self.h.send(PlatformEvent::Resized {
            size,
            scale_factor: 1.0,
        });
    }

    /// Một thao tác ngẫu nhiên; trả tên của nó cho thông báo lỗi.
    fn step(&mut self, rng: &mut Rng) -> &'static str {
        let along = rng.below(700) as f32 - 50.0;
        let held = |drag: &Option<Drag>| drag.as_ref().is_some_and(|drag| drag.held.is_some());
        match rng.below(20) {
            0..=3 => {
                self.press(rng);
                "nhấn"
            }
            4..=9 => {
                self.drag_to(along);
                "rê"
            }
            10 | 11 => {
                self.release(along);
                "nhả"
            }
            12 | 13 => {
                self.key(rng);
                "phím"
            }
            14 => {
                self.hit[10] |= held(&self.drag);
                self.tick();
                "dựng lại"
            }
            15 => {
                self.hit[9] |= held(&self.drag);
                self.resize([200.0, 300.0, 600.0, 640.0][rng.below(4)]);
                "đổi cỡ cửa sổ"
            }
            16 => {
                let slots = &mut self.h.app_mut().slots;
                if slots.len() > 1 && rng.chance(50) {
                    slots.pop();
                } else if slots.len() < 5 {
                    slots.push(Slot::random(rng));
                } else {
                    return "thêm bớt ô (đã đủ)";
                }
                self.cancel(11);
                self.tick();
                "thêm bớt ô"
            }
            17 => {
                let app = self.h.app_mut();
                app.disabled = !app.disabled;
                self.cancel(12);
                self.tick();
                "vô hiệu"
            }
            18 => {
                let app = self.h.app_mut();
                app.modal = !app.modal;
                self.cancel(12);
                self.tick();
                "modal"
            }
            _ => {
                self.cancel(13);
                self.h.window_focus(false).window_focus(true);
                "mất focus cửa sổ"
            }
        }
    }

    fn check(&self, what: &str) {
        let sent = &self.h.app().sent;
        assert_eq!(sent.len(), self.expected.len(), "{what}: số thông điệp");
        for (sent, want) in sent.iter().zip(&self.expected) {
            let sent: Vec<f64> = sent.iter().copied().map(f64::from).collect();
            let close = |(a, b): (&f64, &f64)| (a - b).abs() < 0.05;
            assert!(
                sent.len() == want.len() && sent.iter().zip(want).all(close),
                "{what}: phát {sent:?}, chờ {want:?}"
            );
        }
        let state = self.h.ui_app().runtime().state(&split_id());
        let kept = state.expect("split").split_sizes.is_some();
        let held = self.drag.as_ref().is_some_and(|drag| drag.held.is_some());
        assert_eq!(kept, held, "{what}: cỡ tạm");
        let spans = self.spans();
        let mut edge = 0.0;
        for &(start, extent) in &spans {
            assert_eq!(start, edge, "{what}: hở hay chồng ở {spans:?}");
            edge = start + extent;
        }
        assert_eq!(edge, self.length, "{what}: phủ kín");
        for (&(_, got), want) in spans.iter().step_by(2).zip(self.visible()) {
            // Mỗi mép làm tròn vào pixel nên bề của ô lệch tới một pixel.
            assert!(
                (f64::from(got) - want).abs() <= 1.01,
                "{what}: ô rộng {got}, chờ {want}"
            );
        }
    }
}

fn window(axis: SplitAxis, length: f32) -> Size {
    match axis {
        SplitAxis::Row => Size::new(length, 100.0),
        SplitAxis::Column => Size::new(100.0, length),
    }
}

#[test]
fn random_input_matches_the_reference_model() {
    let mut hit = [false; CELLS.len()];
    for seed in 1..=120u64 {
        let mut rng = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut model = Model::new(&mut rng);
        model.check(&format!("hạt {seed}, lúc đầu"));
        for step in 0..80 {
            let what = model.step(&mut rng);
            model.check(&format!("hạt {seed}, bước {step} ({what})"));
        }
        for (all, one) in hit.iter_mut().zip(model.hit) {
            *all |= one;
        }
    }
    let missing: Vec<_> = CELLS.iter().zip(hit).filter(|(_, hit)| !hit).collect();
    assert!(missing.is_empty(), "ô chưa phủ: {missing:?}");
}
