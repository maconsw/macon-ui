//! Test của bit invalidation sinh trong dựng lại (U-R2; ADR 0017 QĐ-2, QĐ-5 (A)); chỉ biên dịch khi test.
//!
//! # Oracle
//!
//! Oracle **không** dùng hàm phân loại (`invalidation::classify*`) hay bit nào: nó so hai khung liên tiếp do **đường
//! vẽ toàn cây** tạo ra (chính `UiApp`: layout cả cây, rồi `paint::paint_traced`, cùng đầu vào với lần vẽ thật). Mỗi
//! khung, danh sách mà lần vẽ lại đó trả về phải bằng danh sách đã gửi tới host, và **vết vẽ** (nguồn duy nhất của lệnh
//! trong `Frame`) phải khớp danh sách đã gửi đó từng lệnh, theo thứ tự, kể cả clip (`trace_mismatch`): một lệnh có trên
//! màn hình mà vết bỏ sót không lọt qua các phép so ở dưới. Mỗi lệnh vẽ được gán cho nút phát ra nó và phần của
//! nút (`PaintPart`; nền gốc: thân của nút gốc; thanh cuộn: `ScrollView` của nó; vòng focus: nút đang focus). Từ đó, với
//! mỗi nút (ghép theo `WidgetId` và đời): hình học (`rect`, `content`, `wrap_width`, `clip`, `measured`, `content_size`, `scroll`,
//! `columns`),
//! danh sách id con, lệnh vẽ của từng phần; và cả danh sách lệnh của khung theo thứ tự phát toàn cục.
//!
//! **Giới hạn** (ghi theo bài học U-R1): oracle dùng chung layout và paint với đường thật. Thứ được kiểm ở đây là
//! **bit**, không phải layout hay paint: một lỗi chung của layout/paint làm hai khung cùng sai theo một cách, và bit
//! vẫn được so đúng với khung (sai) đó. Tính đúng của layout có ca tính tay riêng (`tests/rebuild_layout.rs`), của
//! paint có golden. Ngoài ra `hand_computed_bits_match_the_adr_table` là các ca có kết quả kỳ vọng **tính tay** từ
//! bảng QĐ-2, không qua oracle.
//!
//! # Các phép kiểm
//!
//! - **(a) bit sinh ra ⊇ bit tối thiểu** (`minimal_violations`), mỗi khung so với khung trước:
//!   - nút mới hay bị đặt lại (đời mới) phải có `STRUCTURE`; nút giữ đời mà danh sách id con đổi phải có `STRUCTURE`;
//!   - nút giữ đời có lệnh vẽ đổi mà hình học của nó **và** của cha không đổi phải có `PAINT`, trừ phụ thuộc vẽ khai
//!     báo duy nhất có trong cây thử (QĐ-3 quy tắc 4): một tổ tiên đổi `surface` và mang `PAINT` (màu chữ theo nền);
//!   - có hình học nào đổi thì phải có **ít nhất một** nút mang `LAYOUT` hay `STRUCTURE`. Không chặt hơn được khi chưa
//!     có lan truyền (U-R3): bit là **nông**, nên con của một panel đổi padding, hay anh em sau một nhãn dài ra, dời chỗ
//!     mà không có bit riêng; tập "nút có thể gây ra" một thay đổi hình học là cả cây (cha, anh em, con cháu).
//! - **(a') đủ để dựng lại** (`simulate`): mô phỏng một đường tăng dần chỉ dùng bit: cấu trúc **theo nút**: nút không
//!   có `STRUCTURE` giữ danh sách con của khung trước, đời mới không có `STRUCTURE` không được tạo (bit của nút khác
//!   không thay cho nó); không nút nào có `LAYOUT`/`STRUCTURE` thì giữ toàn bộ hình học cũ; mỗi nút giữ lệnh vẽ cũ (theo từng
//!   phần: thân, thanh cuộn, vòng focus) trừ khi có `PAINT`, hình học của nó hay của cha đổi (quy tắc 3), hoặc phụ thuộc
//!   nền ở trên; nút đời mới chỉ được vẽ nếu có `STRUCTURE` hay `PAINT`. Các phần được **ghép lại theo thứ tự phát**
//!   (`paint_order`: mô hình độc lập của duyệt cây trong `paint`, dựng từ cây) và danh sách ghép lại phải **bằng** danh
//!   sách đầy đủ, lệnh theo lệnh, kể cả thứ tự giữa các nút (lệnh vẽ chồng nhau: thứ tự là kết quả).
//! - **(b) bỏ bit thì lệch**: với mỗi nút và mỗi bit `PAINT`/`LAYOUT`/`STRUCTURE` nó mang, bỏ đúng bit đó rồi mô phỏng
//!   lại; đếm số lần khung lệch (bit cần) và không lệch (bit dư, cho phép: siêu tập an toàn). Mỗi loại bit phải có ca
//!   cần. Độ mịn của mô phỏng là giới hạn: cấu trúc và lệnh vẽ theo nút, nhưng hình học được giữ hay tính lại **cả
//!   cây** (chưa có cache layout theo nút), nên bỏ `LAYOUT` của một nút khi nút khác còn `LAYOUT`/`STRUCTURE` không lệch
//!   ở phần hình học.
//! - **Chính xác ở đời mới** (Codex u-r2-r5 #1): nút mới hay bị đặt lại mang **đúng** `FRESH` (`STRUCTURE`, `LAYOUT`,
//!   `PAINT`), hợp đồng của runtime cho đời mới. (a) và (a') chỉ cần `STRUCTURE` ở đó (mô phỏng lấy danh sách con và lệnh
//!   vẽ mới của đời mới từ bit đó), nên không bắt một đời mới thiếu `LAYOUT`/`PAINT`.
//! - **Chính xác ở khung không đổi**: khung không có thay đổi nào (chỉ vẽ lại, hay dựng lại cây y hệt) phải có bit
//!   rỗng ở **mọi** nút: bắt bit không được đặt lại giữa hai khung (siêu tập không bị (a) bắt).

use std::collections::HashMap;

use crate::app::{UiApp, UiError, UiFrameStats};
use crate::components::{BorderRole, Element, ElementKind, SurfaceRole};
use crate::engine::display_list::{
    ClipGroup, ClipShape, DisplayList, MAX_CLIP_DEPTH, Primitive, RectPrimitive,
};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::input::{
    ButtonState, Key as InputKey, Modifiers, NamedKey, PointerButton, ScrollDelta,
};
use crate::engine::platform::PlatformEvent;
use crate::engine::text::TextStyle;
use crate::id::{Key, WidgetId};
use crate::invalidation::{FRESH, Invalidation, InvalidationCounts};
use crate::layouts::{FixedAdvanceMeasure, Insets, Length, TextMeasure};
use crate::painter::{PaintPart, TracedCommand};
use crate::runtime::{Ui, UiRuntime};
use crate::testing::{FakeHost, FiredTimer};
use crate::themes::{ColorRole, Theme};
use crate::widgets::canvas::Canvas;
use crate::widgets::list::{ListItem, ListView};
use crate::widgets::split::{Pane, SplitPane};
use crate::widgets::table::{Table, TableColumn, TableRow};
use crate::widgets::tabs::{Tab, TabBar};
use crate::widgets::text_area::{AreaCaret, TextArea, Wrap};
use crate::widgets::text_input::{CaretMetrics, TextInput};
use crate::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

const NONE: Invalidation = Invalidation::NONE;
const PAINT: Invalidation = Invalidation::PAINT;
const LAYOUT: Invalidation = Invalidation::LAYOUT;
const STRUCTURE: Invalidation = Invalidation::STRUCTURE;
const LAYOUT_PAINT: Invalidation = LAYOUT.union(PAINT);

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
}

/// Một giá trị của `options` khác `current` (`options` có ít nhất hai giá trị khác nhau).
fn other<T: Copy + PartialEq>(options: &[T], current: T, rng: &mut Rng) -> T {
    loop {
        let value = options[rng.below(options.len())];
        if value != current {
            return value;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Cây mô tả ngẫu nhiên
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Column,
    Row,
    Stack,
    Panel,
    Scroll,
    Label,
    Button,
}

const CONTAINERS: [Kind; 5] = [
    Kind::Column,
    Kind::Row,
    Kind::Stack,
    Kind::Panel,
    Kind::Scroll,
];
const LEAVES: [Kind; 2] = [Kind::Label, Kind::Button];
/// Độ sâu tối đa (chặn mọi hàm đệ quy trên `Spec`).
const MAX_DEPTH: usize = 4;
const TEXTS: [&str; 6] = ["a", "bb", "ccc dd", "eeee", "f", "gg hh ii jj"];
const COLORS: [Option<ColorRole>; 4] = [
    None,
    Some(ColorRole::Primary),
    Some(ColorRole::Error),
    Some(ColorRole::TextSecondary),
];
const SURFACES: [SurfaceRole; 4] = [
    SurfaceRole::None,
    SurfaceRole::Surface,
    SurfaceRole::Primary,
    SurfaceRole::SurfaceVariant,
];

#[derive(Debug, Clone, PartialEq)]
struct Spec {
    kind: Kind,
    key: Option<u8>,
    text: usize,
    color: Option<ColorRole>,
    surface: SurfaceRole,
    border: BorderRole,
    disabled: bool,
    width: Option<f32>,
    height: Option<f32>,
    padding: Option<f32>,
    gap: f32,
    pressable: bool,
    kids: Vec<Spec>,
}

impl Spec {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            key: None,
            text: 0,
            color: None,
            surface: SurfaceRole::None,
            border: BorderRole::None,
            disabled: false,
            width: None,
            // `ScrollView` thấp để nội dung tràn và cuộn được.
            height: (kind == Kind::Scroll).then_some(40.0),
            padding: None,
            gap: 0.0,
            pressable: true,
            kids: Vec::new(),
        }
    }

    fn random(rng: &mut Rng, depth: usize) -> Self {
        let leaf = depth + 1 >= MAX_DEPTH || rng.chance(45);
        let kind = if leaf {
            LEAVES[rng.below(LEAVES.len())]
        } else {
            CONTAINERS[rng.below(CONTAINERS.len())]
        };
        let mut spec = Self::new(kind);
        spec.text = rng.below(TEXTS.len());
        if rng.chance(30) {
            spec.color = COLORS[rng.below(COLORS.len())];
        }
        if rng.chance(30) {
            spec.surface = SURFACES[rng.below(SURFACES.len())];
        }
        spec.pressable = rng.chance(80);
        if !leaf {
            for _ in 0..rng.below(4) {
                let kid = Self::random(rng, depth + 1);
                spec.kids.push(kid);
            }
            for i in 0..spec.kids.len() {
                if rng.chance(40) {
                    spec.kids[i].key = free_key(&spec.kids, i, rng);
                }
            }
        }
        spec
    }

    fn is_container(&self) -> bool {
        CONTAINERS.contains(&self.kind)
    }

    fn count(&self) -> usize {
        1 + self.kids.iter().map(Self::count).sum::<usize>()
    }

    /// Nút thứ `index` theo thứ tự duyệt trước, kèm độ sâu.
    fn nth(&mut self, index: &mut usize, depth: usize) -> Option<(&mut Spec, usize)> {
        if *index == 0 {
            return Some((self, depth));
        }
        *index -= 1;
        for kid in &mut self.kids {
            if let Some(found) = kid.nth(index, depth + 1) {
                return Some(found);
            }
        }
        None
    }

    fn pick(&mut self, rng: &mut Rng) -> (&mut Spec, usize) {
        let mut index = rng.below(self.count());
        self.nth(&mut index, 0).expect("chỉ số trong cây")
    }

    /// Một đột biến ngẫu nhiên của cây (luôn đổi cây, trừ đổi chỗ hai con không khoá giống hệt nhau); trả tên của nó.
    fn mutate(&mut self, rng: &mut Rng) -> &'static str {
        loop {
            let what = rng.below(15);
            let (node, depth) = self.pick(rng);
            match what {
                0 => {
                    node.color = other(&COLORS, node.color, rng);
                    return "màu";
                }
                1 => {
                    node.surface = other(&SURFACES, node.surface, rng);
                    return "nền";
                }
                2 => {
                    node.border = if node.border == BorderRole::None {
                        BorderRole::Decorative
                    } else {
                        BorderRole::None
                    };
                    return "viền";
                }
                3 => {
                    node.disabled = !node.disabled;
                    return "vô hiệu";
                }
                4 => {
                    let w = Some(20.0 + rng.below(10) as f32 * 10.0);
                    node.width = other(&[None, w], node.width, rng);
                    return "rộng";
                }
                5 => {
                    let h = Some(10.0 + rng.below(8) as f32 * 10.0);
                    node.height = other(&[None, h], node.height, rng);
                    return "cao";
                }
                6 => {
                    node.padding =
                        other(&[None, Some(0.0), Some(4.0), Some(10.0)], node.padding, rng);
                    return "đệm";
                }
                7 if node.is_container() => {
                    node.gap = other(&[0.0, 4.0, 8.0], node.gap, rng);
                    return "khoảng cách";
                }
                8 if !node.is_container() => {
                    node.text = (node.text + 1 + rng.below(TEXTS.len() - 1)) % TEXTS.len();
                    return "chữ";
                }
                9 if node.kind == Kind::Button => {
                    node.pressable = !node.pressable;
                    return "on_press";
                }
                10 if !node.kids.is_empty() => {
                    let i = rng.below(node.kids.len());
                    let key = if rng.chance(30) {
                        None
                    } else {
                        free_key(&node.kids, i, rng)
                    };
                    if key == node.kids[i].key {
                        continue;
                    }
                    node.kids[i].key = key;
                    return "khoá";
                }
                11 if node.is_container() && depth + 1 < MAX_DEPTH && node.kids.len() < 5 => {
                    let mut kid = Self::random(rng, depth + 1);
                    kid.key = if rng.chance(50) {
                        free_key(&node.kids, usize::MAX, rng)
                    } else {
                        None
                    };
                    let at = rng.below(node.kids.len() + 1);
                    node.kids.insert(at, kid);
                    return "thêm";
                }
                12 if !node.kids.is_empty() => {
                    let i = rng.below(node.kids.len());
                    node.kids.remove(i);
                    return "xoá";
                }
                13 if node.kids.len() >= 2 => {
                    let i = rng.below(node.kids.len());
                    let j = (i + 1 + rng.below(node.kids.len() - 1)) % node.kids.len();
                    node.kids.swap(i, j);
                    return "đổi chỗ";
                }
                14 => {
                    if node.is_container() {
                        node.kind = other(&CONTAINERS, node.kind, rng);
                        if node.kind == Kind::Scroll && node.height.is_none() {
                            node.height = Some(40.0);
                        }
                    } else {
                        node.kind = other(&LEAVES, node.kind, rng);
                    }
                    return "loại";
                }
                _ => {}
            }
        }
    }

    fn element(&self) -> Element<Msg> {
        let kids: Vec<Element<Msg>> = self.kids.iter().map(Self::element).collect();
        let text = TEXTS[self.text];
        let mut e = match self.kind {
            Kind::Column => Element::column(kids),
            Kind::Row => Element::row(kids),
            Kind::Stack => Element::stack(kids),
            Kind::Panel => Element::panel(kids),
            Kind::Scroll => Element::scroll_view(kids),
            Kind::Label => Element::label(text),
            Kind::Button if self.pressable => Element::button(text, Msg::Press),
            Kind::Button => Element::new(ElementKind::Button {
                label: text.to_owned(),
                on_press: None,
            }),
        };
        if let Some(key) = self.key {
            e = e.with_key(Key::new(format!("k{key}")));
        }
        if let Some(color) = self.color {
            e = e.color(color);
        }
        e = e
            .surface(self.surface)
            .border(self.border)
            .disabled(self.disabled)
            .gap(self.gap);
        if let Some(w) = self.width {
            e = e.width(Length::Fixed(w));
        }
        if let Some(h) = self.height {
            e = e.height(Length::Fixed(h));
        }
        if let Some(p) = self.padding {
            e = e.padding(Insets::all(p));
        }
        e
    }
}

/// Một khoá chưa có ở các con `kids` (trừ con thứ `skip`), hoặc `None` nếu hết khoá.
fn free_key(kids: &[Spec], skip: usize, rng: &mut Rng) -> Option<u8> {
    let free: Vec<u8> = (0..8u8)
        .filter(|k| {
            kids.iter()
                .enumerate()
                .all(|(j, s)| j == skip || s.key != Some(*k))
        })
        .collect();
    (!free.is_empty()).then(|| free[rng.below(free.len())])
}

// ---------------------------------------------------------------------------------------------
// App thử
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Set(Box<Spec>),
    Dark(bool),
    Press,
    /// Đánh dấu dựng lại, cây giữ nguyên.
    Noop,
}

struct App {
    spec: Spec,
    dark: bool,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Set(spec) => self.spec = *spec,
            Msg::Dark(dark) => self.dark = dark,
            Msg::Press | Msg::Noop => {}
        }
    }

    fn view(&self) -> Element<Msg> {
        self.spec.element()
    }

    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Khung do đường vẽ toàn cây tạo ra (oracle)
// ---------------------------------------------------------------------------------------------

/// Một lệnh vẽ (kèm clip) trong khung.
type Cmd = (Option<Rect>, Primitive);

/// Chỉ số của một phần trong `NodeFacts::parts`.
fn part_index(part: PaintPart) -> usize {
    match part {
        PaintPart::Body => 0,
        PaintPart::Scrollbar => 1,
        PaintPart::Ring => 2,
        PaintPart::Tooltip => 3,
    }
}

#[derive(Debug, Clone)]
struct NodeFacts {
    id: WidgetId,
    /// Thế hệ đời (`UiRuntime::generation`): khác thì nút bị đặt lại.
    life: u64,
    parent: Option<usize>,
    children: Vec<WidgetId>,
    /// `rect`, `content`, `wrap_width`, `clip`, `measured`, `content_size`, `scroll`, `columns` (dạng `Debug`: so theo bit cả `-0.0`, `NaN`).
    geometry: String,
    /// Lệnh vẽ của nút (kèm clip) theo từng phần (`PaintPart`: thân, thanh cuộn, vòng focus, chú thích), theo thứ tự phát.
    parts: [Vec<Cmd>; 4],
    /// `StyleProps::surface` của phần tử (phụ thuộc vẽ khai báo: nền của tổ tiên).
    surface: SurfaceRole,
    /// Bit mà runtime lưu cho nút ở khung này (không dùng trong phần oracle).
    bits: Invalidation,
}

#[derive(Debug, Clone)]
struct Frame {
    nodes: Vec<NodeFacts>,
    /// Mọi lệnh vẽ của khung (kèm clip) theo **thứ tự phát toàn cục** (đúng thứ tự của danh sách đã gửi host).
    list: Vec<Cmd>,
    /// Chủ (chỉ số nút, phần) của từng lệnh của `list`, cùng thứ tự.
    owners: Vec<(usize, PaintPart)>,
    index: HashMap<WidgetId, usize>,
    stats: UiFrameStats,
}

impl Frame {
    /// Nút của khung này ứng với `x` của khung sau: cùng `WidgetId` **và** cùng đời.
    fn old_of(&self, x: &NodeFacts) -> Option<&NodeFacts> {
        self.index
            .get(&x.id)
            .map(|&j| &self.nodes[j])
            .filter(|o| o.life == x.life)
    }
}

fn preorder<Msg>(root: &Element<Msg>) -> Vec<&Element<Msg>> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(element) = stack.pop() {
        out.push(element);
        stack.extend(element.children().iter().rev());
    }
    out
}

/// Chỗ đầu tiên mà vết vẽ khác danh sách đã gửi tới host (`None`: khớp): **cùng lệnh, cùng thứ tự, cùng clip**, không
/// thiếu, không thừa. Một mục của danh sách là lệnh của vết phát không clip (kể cả nhóm clip dựng sẵn của canvas), hoặc
/// một nhóm clip mà `Painter::finish` gom từ các lệnh liền nhau có đúng clip đó. Lệnh của vết có clip rỗng không có trong
/// danh sách (`finish` bỏ chúng: vô hình).
fn trace_mismatch(drawn: &DisplayList, trace: &[TracedCommand]) -> Option<String> {
    let mut commands = trace
        .iter()
        .map(|(_, _, clip, primitive)| (*clip, primitive))
        .enumerate()
        .filter(|(_, (clip, _))| clip.is_none_or(|c| c.size.width > 0.0 && c.size.height > 0.0))
        .peekable();
    for (at, item) in drawn.iter().enumerate() {
        if commands.next_if(|(_, c)| *c == (None, item)).is_some() {
            continue;
        }
        let segment = match item {
            Primitive::Clip(group) => match *group.shape() {
                ClipShape::Rect(clip) => Some((clip, group.content())),
                _ => None,
            },
            _ => None,
        };
        let Some((clip, content)) = segment.filter(|(_, content)| !content.is_empty()) else {
            return Some(format!("mục {at} của danh sách không có trong vết"));
        };
        for (inner, primitive) in content.iter().enumerate() {
            let next = commands.next();
            if next.is_none_or(|(_, c)| c != (Some(clip), primitive)) {
                return Some(format!(
                    "lệnh {inner} trong nhóm clip ở mục {at} của danh sách khác lệnh {:?} của vết",
                    next.map(|(k, _)| k)
                ));
            }
        }
    }
    commands
        .next()
        .map(|(k, _)| format!("lệnh {k} của vết không có trong danh sách"))
}

/// Khung vừa vẽ của `app`, sau một `RedrawRequested` không lỗi. Vết vẽ phải khớp danh sách đã gửi tới host
/// (`trace_mismatch`).
fn capture<A: Ui>(app: &UiApp<A>, host: &mut FakeHost, ctx: &str) -> Frame
where
    A::Msg: Clone + 'static,
{
    capture_with(app, host, ctx, "none")
}

/// Như [`capture`], cho khung có lỗi dựng loại `error` (`error_kind`): khung vẽ cây dự phòng trên layout đã áp cuối,
/// và chính danh sách đó đã tới host, nên oracle so nó như mọi khung đã hiện.
fn capture_with<A: Ui>(app: &UiApp<A>, host: &mut FakeHost, ctx: &str, error: &str) -> Frame
where
    A::Msg: Clone + 'static,
{
    assert_eq!(
        error_kind(app),
        error,
        "{ctx}: last_error {:?}",
        app.last_error()
    );
    let drawn = host.take_draw().unwrap_or_else(|| panic!("{ctx}: chưa vẽ"));
    let (list, trace) = app.paint_trace().expect("vẽ lại khung");
    assert_eq!(list, drawn, "{ctx}: lần vẽ lại khác khung đã vẽ");
    frame_of(app, &drawn, trace, ctx).unwrap_or_else(|why| panic!("{ctx}: {why}"))
}

/// Khung của `app` dựng từ vết vẽ `trace`; `Err` nếu vết khác danh sách `drawn` đã gửi tới host (`trace_mismatch`).
fn frame_of<A: Ui>(
    app: &UiApp<A>,
    drawn: &DisplayList,
    trace: Vec<TracedCommand>,
    ctx: &str,
) -> Result<Frame, String>
where
    A::Msg: Clone + 'static,
{
    if let Some(why) = trace_mismatch(drawn, &trace) {
        return Err(format!("vết vẽ khác danh sách đã gửi tới host: {why}"));
    }
    let layout = app.layout().nodes();
    let elements = preorder(app.built_tree().expect("có cây"));
    assert_eq!(elements.len(), layout.len(), "{ctx}");
    let rt = app.runtime();
    let mut parts: Vec<[Vec<Cmd>; 4]> = vec![Default::default(); layout.len()];
    let mut list = Vec::with_capacity(trace.len());
    let mut owners = Vec::with_capacity(trace.len());
    for (owner, part, clip, primitive) in trace {
        parts[owner][part_index(part)].push((clip, primitive.clone()));
        list.push((clip, primitive));
        owners.push((owner, part));
    }
    let mut children = vec![Vec::new(); layout.len()];
    for node in layout {
        if let Some(parent) = node.parent {
            children[parent].push(node.id.clone());
        }
    }
    let nodes: Vec<NodeFacts> = layout
        .iter()
        .enumerate()
        .map(|(i, n)| NodeFacts {
            id: n.id.clone(),
            life: rt.generation(&n.id).expect("nút có đời"),
            parent: n.parent,
            children: std::mem::take(&mut children[i]),
            geometry: format!(
                "{:?}",
                (
                    n.rect,
                    n.content,
                    n.wrap_width,
                    n.clip,
                    n.measured,
                    n.content_size,
                    n.scroll,
                    &n.columns
                )
            ),
            parts: std::mem::take(&mut parts[i]),
            surface: elements[i].style_props().surface,
            bits: rt.node_id(&n.id).map_or(NONE, |node| rt.invalidation(node)),
        })
        .collect();
    // Bộ đếm của khung bằng đúng bit đã lưu trong các nút.
    let mut counts = InvalidationCounts::default();
    for n in &nodes {
        counts.add(n.bits);
    }
    assert_eq!(counts, app.frame_stats().bit_counts, "{ctx}: bộ đếm bit");
    let index = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id.clone(), i))
        .collect();
    Ok(Frame {
        nodes,
        list,
        owners,
        index,
        stats: app.frame_stats(),
    })
}

/// Hình học của cha của nút `i` (khung `f1`) khác khung trước.
fn parent_moved(f0: &Frame, f1: &Frame, i: usize) -> bool {
    f1.nodes[i].parent.is_some_and(|p| {
        let parent = &f1.nodes[p];
        f0.old_of(parent)
            .is_none_or(|old| old.geometry != parent.geometry)
    })
}

/// Phụ thuộc vẽ khai báo (QĐ-3 quy tắc 4) có trong cây thử: một tổ tiên của nút `i` đổi `surface` và mang `PAINT`.
fn surface_dep(f0: &Frame, f1: &Frame, i: usize, bits: &[Invalidation]) -> bool {
    let mut up = f1.nodes[i].parent;
    while let Some(a) = up {
        let ancestor = &f1.nodes[a];
        if bits[a].contains(PAINT)
            && f0
                .old_of(ancestor)
                .is_none_or(|old| old.surface != ancestor.surface)
        {
            return true;
        }
        up = ancestor.parent;
    }
    false
}

/// (a) Bit tối thiểu suy từ hai khung mà bit của `f1` thiếu (rỗng nếu đủ).
fn minimal_violations(f0: &Frame, f1: &Frame) -> Vec<String> {
    let bits: Vec<Invalidation> = f1.nodes.iter().map(|n| n.bits).collect();
    let mut out = Vec::new();
    let mut moved = None;
    for (i, x) in f1.nodes.iter().enumerate() {
        let Some(old) = f0.old_of(x) else {
            if !x.bits.contains(STRUCTURE) {
                out.push(format!("{}: đời mới thiếu STRUCTURE ({:?})", x.id, x.bits));
            }
            continue;
        };
        if old.children != x.children && !x.bits.contains(STRUCTURE) {
            out.push(format!("{}: con đổi, thiếu STRUCTURE ({:?})", x.id, x.bits));
        }
        if old.geometry != x.geometry {
            moved.get_or_insert_with(|| x.id.clone());
        } else if old.parts != x.parts
            && !x.bits.contains(PAINT)
            && !parent_moved(f0, f1, i)
            && !surface_dep(f0, f1, i, &bits)
        {
            out.push(format!(
                "{}: lệnh vẽ đổi, hình học không đổi, thiếu PAINT ({:?})",
                x.id, x.bits
            ));
        }
    }
    if let Some(id) = moved
        && !bits.iter().any(|b| b.intersects(LAYOUT.union(STRUCTURE)))
    {
        out.push(format!(
            "{id}: hình học đổi, không nút nào có LAYOUT/STRUCTURE"
        ));
    }
    out
}

/// (a') Dựng khung `f1` từ khung `f0` chỉ theo `bits` (xem tài liệu module); `Some(lý do)` nếu kết quả lệch `f1`.
fn simulate(f0: &Frame, f1: &Frame, bits: &[Invalidation]) -> Option<String> {
    let any = |b: Invalidation| bits.iter().any(|x| x.intersects(b));
    // Cấu trúc, **theo nút** (Codex u-r2-r2 #2): nút có `STRUCTURE` lấy danh sách con mới; nút giữ đời không có nó giữ
    // danh sách con của khung trước; đời mới không có nó thì mô phỏng không tạo được (không có gì để giữ). Gốc là nút 0
    // của cả hai khung, nên cây mô phỏng bằng cây đầy đủ khi và chỉ khi mọi nút có danh sách con dự đoán bằng danh sách
    // thật. `STRUCTURE` của một nút khác (ví dụ con mới vẫn `FRESH`) không thay cho bit của cha.
    for (i, x) in f1.nodes.iter().enumerate() {
        let predicted = if bits[i].contains(STRUCTURE) {
            Some(&x.children)
        } else {
            f0.old_of(x).map(|old| &old.children)
        };
        match predicted {
            None => return Some(format!("{}: đời mới không có STRUCTURE", x.id)),
            Some(children) if children != &x.children => {
                return Some(format!(
                    "{}: danh sách con cũ được giữ nhưng đã đổi (bit {:?})",
                    x.id, bits[i]
                ));
            }
            Some(_) => {}
        }
    }
    if !any(LAYOUT.union(STRUCTURE)) {
        // Không nút nào có STRUCTURE: mọi nút giữ đời và danh sách con (đã kiểm ở trên), nên cây giữ nguyên; giữ hình
        // học của khung trước.
        if let Some(x) = f1
            .nodes
            .iter()
            .find(|x| f0.old_of(x).is_none_or(|old| old.geometry != x.geometry))
        {
            return Some(format!("{}: hình học cũ được giữ nhưng đã đổi", x.id));
        }
    }
    // Lệnh của từng nút: phát lại (khung đầy đủ) hay giữ của khung trước.
    let empty: [Vec<Cmd>; 4] = Default::default();
    let mut kept: Vec<&[Vec<Cmd>; 4]> = Vec::with_capacity(f1.nodes.len());
    for (i, x) in f1.nodes.iter().enumerate() {
        let old = f0.old_of(x);
        let repaint = match old {
            None => bits[i].intersects(STRUCTURE.union(PAINT)),
            Some(old) => {
                bits[i].contains(PAINT)
                    || old.geometry != x.geometry
                    || parent_moved(f0, f1, i)
                    || surface_dep(f0, f1, i, bits)
            }
        };
        let predicted = if repaint {
            &x.parts
        } else {
            old.map_or(&empty, |o| &o.parts)
        };
        if predicted != &x.parts {
            return Some(format!(
                "{}: lệnh vẽ cũ được giữ nhưng đã đổi (bit {:?})",
                x.id, bits[i]
            ));
        }
        kept.push(predicted);
    }
    // Ghép lại theo thứ tự phát (mô hình của `paint`, dựng từ cây; cây mô phỏng theo nút đã kiểm bằng cây của `f1` ở
    // trên) rồi so **cả danh sách** với danh sách đầy đủ, kể cả thứ tự giữa các chủ.
    let assembled: Vec<&Cmd> = paint_order(f1)
        .into_iter()
        .flat_map(|(i, part)| &kept[i][part_index(part)])
        .collect();
    let first_diff = (0..assembled.len().max(f1.list.len()))
        .find(|&k| assembled.get(k).copied() != f1.list.get(k));
    first_diff.map(|k| {
        let owner = f1
            .owners
            .get(k)
            .map(|&(i, part)| (f1.nodes[i].id.to_string(), part));
        format!(
            "danh sách ghép lại ({} lệnh) khác khung đầy đủ ({} lệnh) từ lệnh {k} (chủ: {owner:?})",
            assembled.len(),
            f1.list.len()
        )
    })
}

/// Thứ tự phát các phần (`PaintPart`) của khung `f`, mô hình **độc lập** của duyệt cây trong `paint` (không đọc vết
/// vẽ): thân của mỗi nút theo thứ tự duyệt trước, thanh cuộn của nút sau mọi hậu duệ của nó, rồi vòng focus của các nút
/// theo thứ tự cây (chỉ nút đang focus có lệnh ở phần này), rồi chú thích (chỉ phần tử của nó có lệnh).
fn paint_order(f: &Frame) -> Vec<(usize, PaintPart)> {
    enum Visit {
        Enter(usize),
        Exit(usize),
    }
    let mut out = Vec::with_capacity(4 * f.nodes.len());
    let mut stack: Vec<Visit> = Vec::new();
    if !f.nodes.is_empty() {
        stack.push(Visit::Enter(0));
    }
    while let Some(visit) = stack.pop() {
        match visit {
            Visit::Enter(i) => {
                out.push((i, PaintPart::Body));
                stack.push(Visit::Exit(i));
                for child in f.nodes[i].children.iter().rev() {
                    stack.push(Visit::Enter(f.index[child]));
                }
            }
            Visit::Exit(i) => out.push((i, PaintPart::Scrollbar)),
        }
    }
    out.extend((0..f.nodes.len()).map(|i| (i, PaintPart::Ring)));
    out.extend((0..f.nodes.len()).map(|i| (i, PaintPart::Tooltip)));
    out
}

/// `bits` bỏ bit `drop`.
fn without(bits: Invalidation, drop: Invalidation) -> Invalidation {
    [PAINT, Invalidation::COMPOSITE, LAYOUT, STRUCTURE]
        .into_iter()
        .filter(|&b| b != drop && bits.contains(b))
        .fold(NONE, |acc, b| acc | b)
}

/// Đếm của (b): `[PAINT, LAYOUT, STRUCTURE]`.
#[derive(Debug, Default)]
struct Drops {
    tried: [usize; 3],
    needed: [usize; 3],
    /// Lần bỏ `STRUCTURE` theo nút mang nó: `[đời mới, giữ đời mà danh sách con đổi, khác]`, mỗi ô (thử, lệch).
    structure: [(usize, usize); 3],
    /// Số lần rút mẫu (nút bị loại khi có nhiều nút mang bit hơn `limit`).
    sampled: usize,
}

const DROPPED: [Invalidation; 3] = [PAINT, LAYOUT, STRUCTURE];

impl Drops {
    /// (b) Bỏ từng bit của từng nút (tối đa `limit` nút có bit, chọn ngẫu nhiên khi nhiều hơn) rồi mô phỏng lại.
    fn run(&mut self, f0: &Frame, f1: &Frame, rng: &mut Rng, limit: usize) {
        let bits: Vec<Invalidation> = f1.nodes.iter().map(|n| n.bits).collect();
        let mut holders: Vec<usize> = (0..bits.len()).filter(|&i| !bits[i].is_empty()).collect();
        while holders.len() > limit {
            holders.swap_remove(rng.below(holders.len()));
            self.sampled += 1;
        }
        for i in holders {
            for (k, &b) in DROPPED.iter().enumerate() {
                if !bits[i].contains(b) {
                    continue;
                }
                let mut dropped = bits.clone();
                dropped[i] = without(bits[i], b);
                self.tried[k] += 1;
                let needed = simulate(f0, f1, &dropped).is_some();
                self.needed[k] += usize::from(needed);
                if b == STRUCTURE {
                    let x = &f1.nodes[i];
                    let kind = match f0.old_of(x) {
                        None => 0,
                        Some(old) if old.children != x.children => 1,
                        Some(_) => 2,
                    };
                    self.structure[kind].0 += 1;
                    self.structure[kind].1 += usize::from(needed);
                }
            }
        }
    }
}

/// Kiểm (a), (a') của khung `f1` so với `f0`, và bit **đúng** `FRESH` trên mọi đời mới (nút mới hay bị đặt lại);
/// `exact_none`: khung không có thay đổi nào, mọi bit phải rỗng.
fn check(f0: &Frame, f1: &Frame, ctx: &str, exact_none: bool) {
    let violations = minimal_violations(f0, f1);
    assert!(
        violations.is_empty(),
        "{ctx}: thiếu bit tối thiểu: {violations:#?}"
    );
    let not_fresh: Vec<_> = f1
        .nodes
        .iter()
        .filter(|x| f0.old_of(x).is_none() && x.bits != FRESH)
        .map(|x| (x.id.to_string(), x.bits))
        .collect();
    assert!(
        not_fresh.is_empty(),
        "{ctx}: đời mới không mang đúng FRESH: {not_fresh:?}"
    );
    let bits: Vec<Invalidation> = f1.nodes.iter().map(|n| n.bits).collect();
    if let Some(why) = simulate(f0, f1, &bits) {
        panic!("{ctx}: bit không đủ để dựng lại khung: {why}");
    }
    if exact_none {
        let dirty: Vec<_> = f1
            .nodes
            .iter()
            .filter(|n| !n.bits.is_empty())
            .map(|n| (n.id.to_string(), n.bits))
            .collect();
        assert!(
            dirty.is_empty(),
            "{ctx}: khung không đổi mà có bit: {dirty:?}"
        );
        assert_eq!(f1.stats.bit_counts, InvalidationCounts::default(), "{ctx}");
    }
}

fn redraw() -> PlatformEvent {
    PlatformEvent::RedrawRequested
}

fn resized(size: Size, scale_factor: f32) -> PlatformEvent {
    PlatformEvent::Resized { size, scale_factor }
}

/// Tâm của một nút layout loại `tag` chọn ngẫu nhiên (hoặc một điểm ngẫu nhiên nếu không có).
fn target(app: &UiApp<App>, tag: &str, rng: &mut Rng) -> Point {
    let nodes: Vec<Rect> = app
        .layout()
        .nodes()
        .iter()
        .filter(|n| n.tag == tag)
        .map(|n| n.rect)
        .collect();
    match nodes.get(rng.below(nodes.len().max(1))) {
        Some(r) if rng.chance(85) => Point::new(
            r.origin.x + r.size.width / 2.0,
            r.origin.y + r.size.height / 2.0,
        ),
        _ => Point::new(rng.below(320) as f32, rng.below(240) as f32),
    }
}

/// Nhãn của đột biến "viewport bị từ chối rồi trở về" trong fuzz.
const STALE: &str = "viewport bị từ chối";

/// Seed của RNG lấy mẫu (b) ở khung `k` của bước `step` (seed của fuzz `seed`): chỉ phụ thuộc vị trí của khung, không
/// phụ thuộc bit.
fn drop_seed(seed: u64, step: usize, k: usize) -> u64 {
    0xD20B_0000_0000_0000 ^ (seed << 32) ^ ((step as u64) << 8) ^ k as u64
}

/// Đếm của fuzz cây ngẫu nhiên, gom qua các seed.
#[derive(Default)]
struct Fuzz {
    drops: Drops,
    seen: HashMap<&'static str, (usize, usize)>,
    frames: usize,
    /// Khung trở về sau viewport bị từ chối mà hình học đổi (ca của Codex u-r2-r4 #1).
    moved_on_return: usize,
    /// Ghi chuỗi sự kiện đã sinh vào `events` (mỗi bước: nhãn, cây mô tả, theme, viewport, tỉ lệ, cỡ chữ; mỗi khung: sự
    /// kiện nền tảng).
    record: bool,
    events: Vec<String>,
    /// (b) nhận `FRESH` trên mọi nút thay cho bit thật: như một bộ phân loại đánh dấu nhiều nút hơn (chỉ test
    /// `drop_sampling_keeps_the_event_sequence`; `check` vẫn nhận bit thật).
    pad_drops: bool,
}

impl Fuzz {
    /// Một seed: cây ngẫu nhiên, 40 bước đột biến, mỗi khung qua `check` và (b).
    fn seed(&mut self, seed: u64) {
        let mut rng = Rng(7_000 + seed);
        let mut spec = Spec::random(&mut rng, 0);
        let mut dark = false;
        let mut size = Size::new(320.0, 240.0);
        let mut scale = 1.0f32;
        let mut advance = 0.6f32;
        let mut window_focused = true;
        let mut host = FakeHost::new();
        host.set_measure(FixedAdvanceMeasure::new(advance));
        let mut app = UiApp::new(App {
            spec: spec.clone(),
            dark,
        });
        app.handle(resized(size, scale), &mut host);
        app.handle(redraw(), &mut host);
        let mut f0 = capture(&app, &mut host, &format!("seed {seed} khung đầu"));
        assert!(
            f0.nodes.iter().all(|n| n.bits == FRESH),
            "seed {seed}: khung đầu mọi nút là đời mới"
        );
        for step in 0..40 {
            // Mỗi phần tử: (sự kiện trước khung, khung không đổi?) — một đột biến mỗi khung. `failing` khung đầu là khung
            // dựng lỗi (`Layout`): vẽ cây dự phòng, oracle vẫn so chúng như mọi khung đã hiện.
            let mut batches: Vec<(Vec<PlatformEvent>, bool)> = Vec::new();
            let mut failing = 0usize;
            let label = match rng.below(21) {
                0..=8 => {
                    let label = spec.mutate(&mut rng);
                    app.post(
                        app.last_scope(),
                        [Msg::Set(Box::new(spec.clone()))],
                        &mut host,
                    );
                    batches.push((Vec::new(), false));
                    label
                }
                9 => {
                    dark = !dark;
                    app.post(app.last_scope(), [Msg::Dark(dark)], &mut host);
                    batches.push((Vec::new(), false));
                    "theme"
                }
                10 => {
                    scale = other(&[1.0, 1.25, 2.0], scale, &mut rng);
                    batches.push((vec![resized(size, scale)], false));
                    "scale"
                }
                11 => {
                    size = other(
                        &[
                            Size::new(320.0, 240.0),
                            Size::new(200.0, 300.0),
                            Size::new(480.0, 120.0),
                        ],
                        size,
                        &mut rng,
                    );
                    batches.push((vec![resized(size, scale)], false));
                    "viewport"
                }
                12 => {
                    advance = other(&[0.5, 0.6, 0.7], advance, &mut rng);
                    host.set_measure(FixedAdvanceMeasure::new(advance));
                    batches.push((Vec::new(), false));
                    "font"
                }
                13 => {
                    let position = target(&app, "button", &mut rng);
                    batches.push((vec![PlatformEvent::PointerMoved { position }], false));
                    "hover"
                }
                14 => {
                    let position = target(&app, "button", &mut rng);
                    for state in [ButtonState::Pressed, ButtonState::Released] {
                        let event = PlatformEvent::PointerButton {
                            button: PointerButton::Primary,
                            state,
                            position,
                        };
                        batches.push((vec![event], false));
                    }
                    "press"
                }
                15 => {
                    let tab = [ButtonState::Pressed, ButtonState::Released].map(|state| {
                        PlatformEvent::key(
                            InputKey::Named(NamedKey::Tab),
                            state,
                            false,
                            Modifiers::default(),
                        )
                    });
                    batches.push((tab.to_vec(), false));
                    "focus"
                }
                16 => {
                    let position = target(&app, "scroll_view", &mut rng);
                    // `y < 0` cuộn xuống (độ lệch tăng), `y > 0` cuộn lên (`dispatch`: độ lệch đổi `-y` dòng).
                    let y = if rng.chance(70) { -3.0 } else { 3.0 };
                    let event = PlatformEvent::Scroll {
                        delta: ScrollDelta::Lines { x: 0.0, y },
                        position,
                    };
                    batches.push((vec![event], false));
                    "scroll"
                }
                17 => {
                    window_focused = !window_focused;
                    batches.push((vec![PlatformEvent::FocusChanged(window_focused)], false));
                    "window focus"
                }
                18 => {
                    app.post(app.last_scope(), [Msg::Noop], &mut host);
                    batches.push((Vec::new(), true));
                    "noop"
                }
                19 => {
                    // Viewport bị từ chối (layout không áp được, khung vẽ cây dự phòng trên layout cũ), thêm 0–2 khung dự
                    // phòng; mỗi khung dự phòng có thể kèm cuộn, hover hay focus cửa sổ; rồi trở về **đúng** viewport và
                    // tỉ lệ cũ (Codex u-r2-r4 #1). Vị trí tính trước, trên layout hiện tại: layout không đổi tới khung
                    // trở về.
                    let mut stale = vec![vec![resized(Size::new(2.0e7, size.height), scale)]];
                    for _ in 0..rng.below(3) {
                        stale.push(Vec::new());
                    }
                    for events in &mut stale {
                        if rng.chance(75) {
                            // Cuộn chiếm một nửa: nó là đầu vào mà layout cũ không áp (độ lệch vào state).
                            events.push(match rng.below(4) {
                                0 | 3 => PlatformEvent::Scroll {
                                    delta: ScrollDelta::Lines {
                                        x: 0.0,
                                        y: if rng.chance(70) { -3.0 } else { 3.0 },
                                    },
                                    position: target(&app, "scroll_view", &mut rng),
                                },
                                1 => PlatformEvent::PointerMoved {
                                    position: target(&app, "button", &mut rng),
                                },
                                _ => {
                                    window_focused = !window_focused;
                                    PlatformEvent::FocusChanged(window_focused)
                                }
                            });
                        }
                    }
                    failing = stale.len();
                    batches.extend(stale.into_iter().map(|events| (events, false)));
                    batches.push((vec![resized(size, scale)], false));
                    STALE
                }
                _ => {
                    batches.push((Vec::new(), true));
                    "redraw"
                }
            };
            if self.record {
                self.events.push(format!(
                    "bước {step} ({label}): {spec:?}, tối {dark}, cỡ {size:?}, tỉ lệ {scale}, chữ {advance}"
                ));
            }
            let last = batches.len() - 1;
            for (k, (events, exact_none)) in batches.into_iter().enumerate() {
                if self.record {
                    self.events
                        .push(format!("bước {step} khung {k}: {events:?}"));
                }
                for event in events {
                    app.handle(event, &mut host);
                }
                app.handle(redraw(), &mut host);
                let ctx = format!("seed {seed} bước {step} ({label}, khung {k})");
                let error = if k < failing { "layout" } else { "none" };
                let f1 = capture_with(&app, &mut host, &ctx, error);
                check(&f0, &f1, &ctx, exact_none);
                // Ca của Codex u-r2-r4 #1: khung trở về đổi hình học (độ lệch cuộn đặt trên cây dự phòng được áp) trong
                // khi viewport và tỉ lệ bằng giá trị trước khi bị từ chối.
                if label == STALE
                    && k == last
                    && f1
                        .nodes
                        .iter()
                        .any(|x| f0.old_of(x).is_some_and(|old| old.geometry != x.geometry))
                {
                    self.moved_on_return += 1;
                }
                // (b) lấy mẫu bằng RNG **riêng** của khung (Codex u-r2-r5 #2): số lần rút phụ thuộc số nút có bit, nên
                // dùng chung `rng` thì một bộ phân loại khác (bản gốc so với mutation) làm đổi chuỗi sự kiện sau đó.
                let mut sample = Rng(drop_seed(seed, step, k));
                if self.pad_drops {
                    let mut padded = f1.clone();
                    for n in &mut padded.nodes {
                        n.bits = FRESH;
                    }
                    self.drops.run(&f0, &padded, &mut sample, 12);
                } else {
                    self.drops.run(&f0, &f1, &mut sample, 12);
                }
                let changed = f1.nodes.iter().any(|n| !n.bits.is_empty());
                let entry = self.seen.entry(label).or_default();
                entry.0 += 1;
                entry.1 += usize::from(changed);
                self.frames += 1;
                f0 = f1;
            }
        }
    }
}

#[test]
fn generated_bits_cover_the_minimal_bits_of_random_mutations() {
    let mut fuzz = Fuzz::default();
    for seed in 0..60u64 {
        fuzz.seed(seed);
    }
    let Fuzz {
        drops,
        seen,
        frames,
        moved_on_return,
        ..
    } = fuzz;
    let mut labels: Vec<_> = seen.iter().collect();
    labels.sort();
    eprintln!("{frames} khung; theo đột biến (khung, khung có bit): {labels:?}");
    eprintln!(
        "bỏ bit (PAINT, LAYOUT, STRUCTURE): thử {:?}, lệch {:?}",
        drops.tried, drops.needed
    );
    eprintln!(
        "bỏ STRUCTURE theo nút (thử, lệch): đời mới {:?}, con đổi {:?}, khác {:?}",
        drops.structure[0], drops.structure[1], drops.structure[2]
    );
    eprintln!("khung trở về sau viewport bị từ chối mà hình học đổi: {moved_on_return}");
    assert!(
        moved_on_return > 0,
        "fuzz chưa có khung trở về đổi hình học (Codex u-r2-r4 #1)"
    );
    // STRUCTURE của đời mới và của cha có danh sách con đổi là bit bắt buộc: bỏ nó thì mô phỏng phải lệch, dù nút khác
    // vẫn có STRUCTURE (Codex u-r2-r2 #2).
    for (kind, (tried, needed)) in drops.structure.iter().take(2).enumerate() {
        assert_eq!(
            tried, needed,
            "bỏ STRUCTURE bắt buộc (loại {kind}) không lệch"
        );
        assert!(*tried > 0, "chưa thử bỏ STRUCTURE loại {kind}");
    }
    for label in [
        "màu",
        "nền",
        "viền",
        "vô hiệu",
        "rộng",
        "cao",
        "đệm",
        "khoảng cách",
        "chữ",
        "on_press",
        "khoá",
        "thêm",
        "xoá",
        "đổi chỗ",
        "loại",
        "theme",
        "scale",
        "viewport",
        "font",
        "hover",
        "press",
        "focus",
        "scroll",
        "window focus",
        STALE,
    ] {
        let (n, with_bits) = seen.get(label).copied().unwrap_or_default();
        assert!(
            with_bits > 0,
            "đột biến `{label}` chưa sinh bit nào ({n} khung)"
        );
    }
    for (k, needed) in drops.needed.iter().enumerate() {
        assert!(
            *needed > 0,
            "bit {:?}: chưa có ca bỏ bit mà khung lệch",
            DROPPED[k]
        );
    }
}

/// Chuỗi sự kiện của một seed không phụ thuộc bit (Codex u-r2-r5 #2): (b) lấy mẫu bằng RNG riêng, nên chạy lại cùng
/// seed với (b) nhận `FRESH` trên mọi nút (như một bộ phân loại đánh dấu nhiều nút hơn: nhiều nút có bit hơn giới hạn
/// lấy mẫu, nhiều lần rút hơn) sinh **đúng** chuỗi sự kiện của lần chạy với bit thật.
#[test]
fn drop_sampling_keeps_the_event_sequence() {
    let run = |pad_drops: bool| {
        let mut fuzz = Fuzz {
            record: true,
            pad_drops,
            ..Fuzz::default()
        };
        for seed in 0..4u64 {
            fuzz.seed(seed);
        }
        fuzz
    };
    let real = run(false);
    let padded = run(true);
    assert!(
        padded.drops.sampled > real.drops.sampled,
        "lần chạy độn phải rút mẫu nhiều hơn: {} so với {}",
        padded.drops.sampled,
        real.drops.sampled
    );
    let first_diff = (0..real.events.len().max(padded.events.len()))
        .find(|&i| real.events.get(i) != padded.events.get(i));
    assert_eq!(
        first_diff.map(|i| (real.events.get(i), padded.events.get(i))),
        None,
        "chuỗi sự kiện đổi theo bit ({} so với {} mục)",
        real.events.len(),
        padded.events.len()
    );
}

// ---------------------------------------------------------------------------------------------
// Ca tính tay (không qua oracle): bit kỳ vọng suy trực tiếp từ bảng QĐ-2
// ---------------------------------------------------------------------------------------------

fn label(text: usize) -> Spec {
    let mut spec = Spec::new(Kind::Label);
    spec.text = text;
    spec
}

/// Cây của ca tính tay (13 widget, id ghi bên phải):
///
/// ```text
/// column                         gốc
///   label "a"                    gốc/#0
///   button "bb" (khoá k1)        gốc/k1
///   panel                        gốc/#1
///     label "ccc dd"             gốc/#1/#0
///   scroll_view (cao 40)         gốc/#2
///     column                     gốc/#2/#0
///       label × 6                gốc/#2/#0/#0..#5
/// ```
fn hand_tree() -> Spec {
    let mut button = Spec::new(Kind::Button);
    button.key = Some(1);
    button.text = 1;
    let mut panel = Spec::new(Kind::Panel);
    panel.kids.push(label(2));
    let mut content = Spec::new(Kind::Column);
    content.kids = (0..6).map(|_| label(3)).collect();
    let mut scroll = Spec::new(Kind::Scroll);
    scroll.kids.push(content);
    let mut root = Spec::new(Kind::Column);
    root.kids = vec![label(0), button, panel, scroll];
    root
}

fn root() -> WidgetId {
    WidgetId::root()
}

fn pos(parent: WidgetId, i: usize) -> WidgetId {
    parent.positional_child(i)
}

/// Bit khác rỗng của khung, theo thứ tự cây.
fn dirty<A: Ui>(app: &UiApp<A>) -> Vec<(WidgetId, Invalidation)>
where
    A::Msg: Clone + 'static,
{
    let rt = app.runtime();
    app.layout()
        .nodes()
        .iter()
        .filter_map(|n| {
            let bits = rt.invalidation(rt.node_id(&n.id)?);
            (!bits.is_empty()).then(|| (n.id.clone(), bits))
        })
        .collect()
}

fn counts(paint: u64, layout: u64, structure: u64) -> InvalidationCounts {
    InvalidationCounts {
        paint,
        composite: 0,
        layout,
        structure,
    }
}

struct Hand {
    app: UiApp<App>,
    host: FakeHost,
    spec: Spec,
}

impl Hand {
    fn set(&mut self, f: impl FnOnce(&mut Spec)) {
        f(&mut self.spec);
        self.app.post(
            self.app.last_scope(),
            [Msg::Set(Box::new(self.spec.clone()))],
            &mut self.host,
        );
        self.frame();
    }

    fn send(&mut self, event: PlatformEvent) {
        self.app.handle(event, &mut self.host);
        self.frame();
    }

    fn frame(&mut self) {
        self.app.handle(redraw(), &mut self.host);
        assert!(self.app.last_error().is_none());
    }

    fn center(&self, id: &WidgetId) -> Point {
        let r = self.app.layout().get(id).expect("có nút").rect;
        Point::new(
            r.origin.x + r.size.width / 2.0,
            r.origin.y + r.size.height / 2.0,
        )
    }

    #[track_caller]
    fn expect(&self, step: &str, bits: &[(WidgetId, Invalidation)], counted: InvalidationCounts) {
        assert_eq!(dirty(&self.app), bits, "{step}: bit theo nút");
        assert_eq!(self.app.frame_stats().bit_counts, counted, "{step}: bộ đếm");
    }

    #[track_caller]
    fn expect_all(&self, step: &str, bits: Invalidation) {
        let all: Vec<_> = self
            .app
            .layout()
            .nodes()
            .iter()
            .map(|n| (n.id.clone(), bits))
            .collect();
        assert_eq!(all.len(), 13);
        let n = all.len() as u64;
        let c = |b: Invalidation| if bits.contains(b) { n } else { 0 };
        self.expect(step, &all, counts(c(PAINT), c(LAYOUT), c(STRUCTURE)));
    }
}

#[test]
fn hand_computed_bits_match_the_adr_table() {
    let a = pos(root(), 0);
    let b = root().keyed_child(Key::new("k1"));
    let panel = pos(root(), 1);
    let c = pos(panel.clone(), 0);
    let scroll = pos(root(), 2);
    let spec = hand_tree();
    let mut host = FakeHost::new();
    host.set_measure(FixedAdvanceMeasure::new(0.6));
    let mut h = Hand {
        app: UiApp::new(App {
            spec: spec.clone(),
            dark: false,
        }),
        host,
        spec,
    };
    h.app
        .handle(resized(Size::new(320.0, 240.0), 1.0), &mut h.host);
    h.frame();
    // 1. Khung đầu: 13 đời mới.
    h.expect_all("khung đầu", FRESH);
    let s = h.app.frame_stats();
    assert_eq!(
        (s.nodes_classified, s.node_allocs, s.nodes_removed),
        (0, 13, 0)
    );

    // 2. Chỉ vẽ lại: không dựng lại, không bit.
    h.frame();
    h.expect("chỉ vẽ", &[], counts(0, 0, 0));
    assert_eq!(h.app.frame_stats().nodes_classified, 0);

    // 3. Dựng lại cây y hệt: 13 nút được so, không bit, không cấp nút.
    h.app.post(h.app.last_scope(), [Msg::Noop], &mut h.host);
    h.frame();
    h.expect("cây không đổi", &[], counts(0, 0, 0));
    let s = h.app.frame_stats();
    assert_eq!(
        (s.nodes_classified, s.node_allocs, s.nodes_removed),
        (13, 0, 0)
    );

    // 4. Màu chữ của nhãn: `StyleProps.color` → PAINT.
    h.set(|s| s.kids[0].color = Some(ColorRole::Error));
    h.expect("màu", &[(a.clone(), PAINT)], counts(1, 0, 0));

    // 5. Bề rộng của nút: `LayoutProps.width` → LAYOUT.
    h.set(|s| s.kids[1].width = Some(90.0));
    h.expect("rộng", &[(b.clone(), LAYOUT)], counts(0, 1, 0));

    // 6. Chữ của nhãn: `Label.text` → LAYOUT | PAINT.
    h.set(|s| s.kids[2].kids[0].text = 4);
    h.expect("chữ", &[(c.clone(), LAYOUT_PAINT)], counts(1, 1, 0));

    // 7. Thêm một nhãn không khoá vào cuối panel: STRUCTURE trên panel, đời mới trên nhãn.
    let d = pos(panel.clone(), 1);
    h.set(|s| s.kids[2].kids.push(label(5)));
    h.expect(
        "thêm",
        &[(panel.clone(), STRUCTURE), (d.clone(), FRESH)],
        counts(1, 1, 2),
    );
    let s = h.app.frame_stats();
    assert_eq!(
        (s.nodes_classified, s.node_allocs, s.nodes_removed),
        (13, 1, 0)
    );
    let d_node = h.app.runtime().node_id(&d).expect("nhãn mới có nút");

    // 8. Bỏ nó: STRUCTURE trên panel; đời của nhãn được ghi theo đúng `NodeId` của nó.
    h.set(|s| {
        s.kids[2].kids.pop();
    });
    h.expect("xoá", &[(panel.clone(), STRUCTURE)], counts(0, 0, 1));
    let s = h.app.frame_stats();
    assert_eq!((s.nodes_classified, s.nodes_removed), (13, 1));
    assert_eq!(h.app.runtime().retired_nodes(), &[d_node]);
    assert_eq!(
        h.app.runtime().invalidation(d_node),
        NONE,
        "đời đã kết thúc"
    );

    // 9-12. Môi trường: toàn cây.
    h.app
        .post(h.app.last_scope(), [Msg::Dark(true)], &mut h.host);
    h.frame();
    h.expect_all("theme", LAYOUT_PAINT);
    h.send(resized(Size::new(320.0, 240.0), 2.0));
    h.expect_all("scale", LAYOUT_PAINT);
    h.send(resized(Size::new(300.0, 200.0), 2.0));
    h.expect_all("viewport", LAYOUT);
    h.host.set_measure(FixedAdvanceMeasure::new(0.7));
    h.frame();
    h.expect_all("font", LAYOUT_PAINT);

    // 13. Cuộn `ScrollView` (con trỏ trên nội dung chỉ có nhãn: không hover): `scroll_offset` → LAYOUT | PAINT trên
    // chính nó; con dời chỗ không có bit riêng (lan truyền là U-R3).
    let at = h.center(&scroll);
    h.send(PlatformEvent::Scroll {
        // Cuộn xuống: độ lệch tăng `-y` dòng.
        delta: ScrollDelta::Lines { x: 0.0, y: -3.0 },
        position: at,
    });
    assert!(h.app.runtime().scroll_offset(&scroll).unwrap() > 0.0);
    h.expect("cuộn", &[(scroll.clone(), LAYOUT_PAINT)], counts(1, 1, 0));

    // 14. Hover nút: `hovered` → PAINT.
    let at = h.center(&b);
    h.send(PlatformEvent::PointerMoved { position: at });
    h.expect("hover", &[(b.clone(), PAINT)], counts(1, 0, 0));

    // 15. Tab: focus vào nút (widget focus được đầu tiên) → PAINT; Tab cũng dựng lại cây y hệt (13 nút được so).
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.app.handle(
            PlatformEvent::key(
                InputKey::Named(NamedKey::Tab),
                state,
                false,
                Modifiers::default(),
            ),
            &mut h.host,
        );
    }
    h.frame();
    assert_eq!(h.app.runtime().focused(), Some(&b));
    h.expect("focus", &[(b.clone(), PAINT)], counts(1, 0, 0));
    assert_eq!(h.app.frame_stats().nodes_classified, 13);

    // 16. Cửa sổ mất focus: vòng focus của nút đang focus → PAINT.
    h.send(PlatformEvent::FocusChanged(false));
    h.expect("focus cửa sổ", &[(b.clone(), PAINT)], counts(1, 0, 0));

    // 17. Nhấn nút: `pressed` → PAINT.
    let at = h.center(&b);
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: at,
    });
    h.expect("nhấn", &[(b.clone(), PAINT)], counts(1, 0, 0));

    // 18. Đổi loại nhãn "a" thành nút: đời mới (STRUCTURE | LAYOUT | PAINT), đời cũ kết thúc; cha giữ dãy khoá con.
    let a_node = h.app.runtime().node_id(&a).expect("nút");
    h.set(|s| s.kids[0].kind = Kind::Button);
    h.expect("loại", &[(a.clone(), FRESH)], counts(1, 1, 1));
    let s = h.app.frame_stats();
    assert_eq!(
        (s.nodes_classified, s.node_allocs, s.nodes_removed),
        (12, 1, 1)
    );
    assert_eq!(h.app.runtime().retired_nodes(), &[a_node]);
}

#[test]
fn bits_of_a_frame_without_changes_are_empty_after_a_frame_with_changes() {
    // Bit thuộc về **một** khung: khung có thay đổi rồi khung không đổi (chỉ vẽ, rồi dựng lại cây y hệt).
    let spec = hand_tree();
    let mut h = Hand {
        app: UiApp::new(App {
            spec: spec.clone(),
            dark: false,
        }),
        host: FakeHost::new(),
        spec,
    };
    h.app
        .handle(resized(Size::new(320.0, 240.0), 1.0), &mut h.host);
    h.frame();
    h.set(|s| s.kids[0].color = Some(ColorRole::Primary));
    assert_eq!(dirty(&h.app).len(), 1);
    h.frame();
    h.expect("chỉ vẽ sau khi đổi", &[], counts(0, 0, 0));
    h.set(|s| s.kids[1].width = Some(50.0));
    assert_eq!(dirty(&h.app).len(), 1);
    h.app.post(h.app.last_scope(), [Msg::Noop], &mut h.host);
    h.frame();
    h.expect("cây y hệt sau khi đổi", &[], counts(0, 0, 0));
}

// ---------------------------------------------------------------------------------------------
// Thứ tự phát toàn cục (Codex u-r2-r1 #3)
// ---------------------------------------------------------------------------------------------

/// Hai khung có **cùng** lệnh theo từng nút nhưng khác thứ tự phát toàn cục (`A₁, B₁, A₂` so với `A₁, A₂, B₁`) không
/// được coi là bằng nhau: mô phỏng ghép lại danh sách theo thứ tự phát rồi so cả danh sách.
#[test]
fn simulation_compares_the_global_paint_order() {
    let b = root().keyed_child(Key::new("k1"));
    let spec = hand_tree();
    let mut h = Hand {
        app: UiApp::new(App {
            spec: spec.clone(),
            dark: false,
        }),
        host: FakeHost::new(),
        spec,
    };
    h.app
        .handle(resized(Size::new(320.0, 240.0), 1.0), &mut h.host);
    h.frame();
    tab(&mut h.app, &mut h.host);
    h.frame();
    assert_eq!(h.app.runtime().focused(), Some(&b));
    let f0 = capture(&h.app, &mut h.host, "khung");
    let none = vec![NONE; f0.nodes.len()];
    assert_eq!(simulate(&f0, &f0.clone(), &none), None, "khung y hệt");
    // Lệnh cuối là vòng focus của nút; đưa nó lên đầu: lệnh theo nút giữ nguyên, thứ tự toàn cục đổi.
    let last = f0.owners.last().copied().expect("có lệnh");
    assert_eq!((f0.nodes[last.0].id.clone(), last.1), (b, PaintPart::Ring));
    let mut ring_first = f0.clone();
    let ring = ring_first.list.pop().expect("có lệnh");
    ring_first.list.insert(0, ring);
    assert!(
        simulate(&f0, &ring_first, &none).is_some(),
        "vòng focus lên trước mọi lệnh"
    );
    // Mọi cặp lệnh liền nhau của hai chủ khác nhau (và khác nhau): đổi chỗ thì mô phỏng phải lệch.
    let mut swaps = 0;
    for k in 0..f0.list.len() - 1 {
        if f0.owners[k].0 == f0.owners[k + 1].0 || f0.list[k] == f0.list[k + 1] {
            continue;
        }
        let mut swapped = f0.clone();
        swapped.list.swap(k, k + 1);
        assert!(
            simulate(&f0, &swapped, &none).is_some(),
            "đổi chỗ lệnh {k} ({:?}) và {} ({:?}) không bị bắt",
            f0.owners[k],
            k + 1,
            f0.owners[k + 1]
        );
        swaps += 1;
    }
    assert!(swaps >= 5, "{swaps} cặp");
}

/// Vết vẽ khác danh sách đã gửi tới host thì không dựng được khung nào (Codex ur2-opt2-r2 #3). Giữ nguyên danh sách, sửa
/// vết: bỏ, lặp hay đổi clip của **từng** lệnh, đổi chỗ từng cặp lệnh liền nhau khác nhau. Mọi lần sửa phải bị bắt; trước
/// đây chúng lọt, vì `Frame::list` và `NodeFacts::parts` cùng lấy từ vết. Hai cây phủ mọi dạng mục của danh sách: lệnh
/// không clip, nhóm clip của `ScrollView`, thanh cuộn, vòng focus, nhóm clip dựng sẵn của canvas.
#[test]
fn a_trace_that_differs_from_the_drawn_list_is_rejected() {
    /// Số lệnh của vết theo dạng: `[không clip, có clip, nhóm clip dựng sẵn, thanh cuộn, vòng focus]`.
    fn every_edit_is_caught<A: Ui>(app: &UiApp<A>, host: &mut FakeHost, name: &str) -> [usize; 5]
    where
        A::Msg: Clone + 'static,
    {
        let drawn = host.take_draw().expect("đã vẽ");
        let (_, trace) = app.paint_trace().expect("vẽ lại khung");
        let reject = |edited: Vec<TracedCommand>, what: &str, k: usize| {
            assert!(
                frame_of(app, &drawn, edited, name).is_err(),
                "{name}: {what} lệnh {k} ({:?}) của vết không bị bắt",
                trace[k]
            );
        };
        assert_eq!(
            frame_of(app, &drawn, trace.clone(), name).err(),
            None,
            "{name}: vết nguyên vẹn"
        );
        for k in 0..trace.len() {
            let mut missing = trace.clone();
            missing.remove(k);
            reject(missing, "bỏ", k);
            let mut repeated = trace.clone();
            repeated.insert(k, trace[k].clone());
            reject(repeated, "lặp", k);
            let moved = Rect::new(Point::new(1.0, 2.0), Size::new(3.0, 4.0));
            for clip in [None, Some(moved)] {
                if clip != trace[k].2 {
                    let mut clipped = trace.clone();
                    clipped[k].2 = clip;
                    reject(clipped, "đổi clip", k);
                }
            }
            if k > 0 && (trace[k - 1].2, &trace[k - 1].3) != (trace[k].2, &trace[k].3) {
                let mut swapped = trace.clone();
                swapped.swap(k - 1, k);
                reject(swapped, "đổi chỗ với lệnh trước", k);
            }
        }
        let count = |f: fn(&TracedCommand) -> bool| trace.iter().filter(|c| f(c)).count();
        [
            count(|c| c.2.is_none()),
            count(|c| c.2.is_some()),
            count(|c| matches!(c.3, Primitive::Clip(_))),
            count(|c| c.1 == PaintPart::Scrollbar),
            count(|c| c.1 == PaintPart::Ring),
        ]
    }
    let mut host = FakeHost::new();
    let mut app = UiApp::new(App {
        spec: hand_tree(),
        dark: false,
    });
    app.handle(resized(Size::new(320.0, 240.0), 1.0), &mut host);
    app.handle(redraw(), &mut host);
    tab(&mut app, &mut host);
    app.handle(redraw(), &mut host);
    let tree = every_edit_is_caught(&app, &mut host, "cây 13 widget");
    let mut host = FakeHost::new();
    let mut app = UiApp::new(WindowCanvas);
    app.handle(resized(Size::new(200.0, 120.0), 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let canvas = every_edit_is_caught(&app, &mut host, "canvas");
    for (k, kind) in [
        "không clip",
        "có clip",
        "nhóm dựng sẵn",
        "thanh cuộn",
        "vòng focus",
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            tree[k] + canvas[k] > 0,
            "chưa có lệnh {kind}: {tree:?} {canvas:?}"
        );
    }
}

/// Bỏ bit `drop` của nút `id` trong bit của khung `f`.
fn dropping(f: &Frame, id: &WidgetId, drop: Invalidation) -> Vec<Invalidation> {
    let mut bits: Vec<Invalidation> = f.nodes.iter().map(|n| n.bits).collect();
    let i = f.index[id];
    bits[i] = without(bits[i], drop);
    bits
}

/// Mô phỏng dựng cấu trúc **theo nút** (Codex u-r2-r2 #2): cha có danh sách con đổi mà không có `STRUCTURE` giữ danh
/// sách con cũ, đời mới không có `STRUCTURE` không được tạo; `STRUCTURE` của một nút khác (ví dụ con mới vẫn `FRESH`)
/// không thay cho bit đó.
#[test]
fn simulation_needs_structure_on_each_changed_parent_and_new_life() {
    let a = pos(root(), 0);
    let panel = pos(root(), 1);
    let d = pos(panel.clone(), 1);
    let spec = hand_tree();
    let mut h = Hand {
        app: UiApp::new(App {
            spec: spec.clone(),
            dark: false,
        }),
        host: FakeHost::new(),
        spec,
    };
    h.app
        .handle(resized(Size::new(320.0, 240.0), 1.0), &mut h.host);
    h.frame();
    let f0 = capture(&h.app, &mut h.host, "đầu");

    // Thêm con: STRUCTURE trên panel, FRESH trên con mới.
    h.set(|s| s.kids[2].kids.push(label(5)));
    let f1 = capture(&h.app, &mut h.host, "thêm");
    let bits: Vec<Invalidation> = f1.nodes.iter().map(|n| n.bits).collect();
    assert_eq!(simulate(&f0, &f1, &bits), None, "thêm: bit đầy đủ");
    assert!(
        simulate(&f0, &f1, &dropping(&f1, &panel, STRUCTURE)).is_some(),
        "thêm: bỏ STRUCTURE của cha (con mới vẫn FRESH) phải lệch"
    );
    assert!(
        simulate(&f0, &f1, &dropping(&f1, &d, STRUCTURE)).is_some(),
        "thêm: bỏ STRUCTURE của đời mới (vẫn LAYOUT | PAINT) phải lệch"
    );

    // Xoá con: STRUCTURE chỉ trên panel.
    h.set(|s| {
        s.kids[2].kids.pop();
    });
    let f2 = capture(&h.app, &mut h.host, "xoá");
    assert!(
        simulate(&f1, &f2, &dropping(&f2, &panel, STRUCTURE)).is_some(),
        "xoá: bỏ STRUCTURE của cha phải lệch"
    );

    // Đổi loại: đời mới FRESH, cha giữ dãy con.
    h.set(|s| s.kids[0].kind = Kind::Button);
    let f3 = capture(&h.app, &mut h.host, "loại");
    let bits: Vec<Invalidation> = f3.nodes.iter().map(|n| n.bits).collect();
    assert_eq!(simulate(&f2, &f3, &bits), None, "loại: bit đầy đủ");
    assert!(
        simulate(&f2, &f3, &dropping(&f3, &a, STRUCTURE)).is_some(),
        "loại: bỏ STRUCTURE của đời mới phải lệch"
    );

    // Thêm hai con vào hai cha khác nhau: bỏ STRUCTURE của **một** cha (cha kia vẫn có) phải lệch.
    h.set(|s| {
        s.kids[2].kids.push(label(5));
        s.kids[3].kids[0].kids.push(label(1));
    });
    let f4 = capture(&h.app, &mut h.host, "thêm hai");
    let content = pos(pos(root(), 2), 0);
    assert!(f4.nodes[f4.index[&content]].bits.contains(STRUCTURE));
    assert!(
        simulate(&f3, &f4, &dropping(&f4, &panel, STRUCTURE)).is_some(),
        "thêm hai: bỏ STRUCTURE của panel phải lệch"
    );
    assert!(
        simulate(&f3, &f4, &dropping(&f4, &content, STRUCTURE)).is_some(),
        "thêm hai: bỏ STRUCTURE của cột trong ScrollView phải lệch"
    );
}

fn tab<A: Ui>(app: &mut UiApp<A>, host: &mut FakeHost)
where
    A::Msg: Clone + 'static,
{
    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.handle(
            PlatformEvent::key(
                InputKey::Named(NamedKey::Tab),
                state,
                false,
                Modifiers::default(),
            ),
            host,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Mốc "đã vẽ" chỉ chốt khi vẽ thành công (Codex u-r2-r1 #1)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum FlakyMsg {
    Bad(bool),
    Press,
}

/// Cột gồm một nút, một nhãn và một canvas. `bad`: painter của canvas trả clip lồng đã ở `MAX_CLIP_DEPTH`, nên bọc thêm
/// clip của canvas thì `paint` lỗi (`PaintError::Clip`), **sau** khi khung đã dựng; `UiApp` gửi danh sách rỗng.
struct Flaky {
    bad: bool,
}

impl Ui for Flaky {
    type Msg = FlakyMsg;

    fn update(&mut self, msg: FlakyMsg) {
        if let FlakyMsg::Bad(bad) = msg {
            self.bad = bad;
        }
    }

    fn view(&self) -> Element<FlakyMsg> {
        let bad = self.bad;
        let canvas = Canvas::new(move |p| {
            if bad {
                nested(MAX_CLIP_DEPTH, p.rect)
            } else {
                let mut list = DisplayList::new();
                list.push_rect(RectPrimitive::new(p.rect, Color::new(0.2, 0.4, 0.6, 1.0)));
                list
            }
        })
        .paint_key(u64::from(bad));
        Element::column(vec![
            Element::button("nút", FlakyMsg::Press),
            Element::label("nhãn"),
            Element::canvas(canvas).height(Length::Fixed(40.0)),
        ])
    }
}

fn center_of<A: Ui>(app: &UiApp<A>, id: &WidgetId) -> Point
where
    A::Msg: Clone + 'static,
{
    let r = app.layout().get(id).expect("có nút").rect;
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

/// Bit của **mọi** nút của khung, theo thứ tự cây.
fn all_bits<A: Ui>(app: &UiApp<A>) -> Vec<(WidgetId, Invalidation)>
where
    A::Msg: Clone + 'static,
{
    let rt = app.runtime();
    app.layout()
        .nodes()
        .iter()
        .map(|n| {
            let bits = rt.node_id(&n.id).map_or(NONE, |node| rt.invalidation(node));
            (n.id.clone(), bits)
        })
        .collect()
}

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

/// Lần vẽ lỗi (danh sách rỗng tới host) không phải "đã vẽ": khung kế tiếp coi mọi nút như chưa từng vẽ (`FRESH`), dù
/// state, môi trường và cây của nó trùng với khung lỗi. Sau một lần vẽ thành công, mốc so là chính lần vẽ đó.
#[test]
fn the_frame_after_a_failed_paint_is_marked_as_never_painted() {
    let mut host = FakeHost::new();
    let mut app = UiApp::new(Flaky { bad: false });
    app.handle(resized(Size::new(200.0, 120.0), 1.0), &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    let button = pos(root(), 0);
    let over = center_of(&app, &button);
    // Khung lỗi vẽ: canvas hỏng, và nút được hover trong cùng khung (state đổi chỉ có ở khung lỗi).
    app.post(app.last_scope(), [FlakyMsg::Bad(true)], &mut host);
    app.handle(PlatformEvent::PointerMoved { position: over }, &mut host);
    app.handle(redraw(), &mut host);
    assert!(
        matches!(app.last_error(), Some(UiError::Paint(_))),
        "{:?}",
        app.last_error()
    );
    // Khung phục hồi: màn hình đang trống, nên mọi nút mang đủ bit.
    app.post(app.last_scope(), [FlakyMsg::Bad(false)], &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    let all = all_bits(&app);
    assert_eq!(all.len(), 4, "{all:?}");
    assert!(
        all.iter().all(|(_, bits)| *bits == FRESH),
        "khung phục hồi: {all:?}"
    );
    assert_eq!(app.frame_stats().bit_counts, counts(4, 4, 4));
    let f1 = capture(&app, &mut host, "phục hồi");
    // Khung kế, không đổi gì: không bit.
    app.handle(redraw(), &mut host);
    let f2 = capture(&app, &mut host, "sau phục hồi");
    check(&f1, &f2, "sau phục hồi", true);
    // Con trỏ rời nút: chỉ nút có PAINT (mốc state là state của lần vẽ phục hồi).
    app.handle(
        PlatformEvent::PointerMoved {
            position: Point::new(199.0, 119.0),
        },
        &mut host,
    );
    app.handle(redraw(), &mut host);
    let f3 = capture(&app, &mut host, "rời nút");
    check(&f2, &f3, "rời nút", false);
    assert_eq!(dirty(&app), vec![(button, PAINT)]);
}

/// Nhiều khung vẽ lỗi liên tiếp: mỗi khung đều coi như chưa vẽ, tới lần vẽ thành công.
#[test]
fn every_frame_after_failed_paints_is_marked_until_one_succeeds() {
    let mut host = FakeHost::new();
    let mut app = UiApp::new(Flaky { bad: true });
    app.handle(resized(Size::new(200.0, 120.0), 1.0), &mut host);
    for _ in 0..3 {
        app.handle(redraw(), &mut host);
        assert!(matches!(app.last_error(), Some(UiError::Paint(_))));
        assert!(all_bits(&app).iter().all(|(_, bits)| *bits == FRESH));
    }
    app.post(app.last_scope(), [FlakyMsg::Bad(false)], &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none());
    assert!(all_bits(&app).iter().all(|(_, bits)| *bits == FRESH));
    app.handle(redraw(), &mut host);
    assert_eq!(dirty(&app), vec![]);
}

/// Bộ đệm `unpainted` (nút chờ chốt mốc "đã vẽ") rỗng sau mỗi khung và giữ dung lượng giữa các khung, cả sau vẽ thành
/// công (`commit_painted`) lẫn vẽ lỗi (`discard_painted`): khung có state đổi chỉ cấp phát khi số nút đổi vượt mức đã có
/// (Codex u-r2-r2 #4).
#[test]
fn the_unpainted_buffer_keeps_its_capacity_across_frames() {
    let mut host = FakeHost::new();
    let mut app = UiApp::new(Flaky { bad: false });
    app.handle(resized(Size::new(200.0, 120.0), 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let button = pos(root(), 0);
    let over = center_of(&app, &button);
    let away = PlatformEvent::PointerMoved {
        position: Point::new(199.0, 119.0),
    };
    // Hover: một nút đổi state, bộ đệm cấp lần đầu.
    app.handle(PlatformEvent::PointerMoved { position: over }, &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none());
    let (len, cap) = app.runtime().unpainted_buffer();
    assert_eq!(len, 0, "rút hết sau khi chốt");
    assert!(cap >= 1, "{cap}");
    // Rời nút (vẽ thành công), rồi chỉ vẽ: cùng dung lượng.
    app.handle(away.clone(), &mut host);
    app.handle(redraw(), &mut host);
    assert_eq!(app.runtime().unpainted_buffer(), (0, cap), "rời nút");
    app.handle(redraw(), &mut host);
    assert_eq!(app.runtime().unpainted_buffer(), (0, cap), "chỉ vẽ");
    // Vẽ lỗi có state đổi: bỏ (không chốt), cùng dung lượng.
    app.post(app.last_scope(), [FlakyMsg::Bad(true)], &mut host);
    app.handle(PlatformEvent::PointerMoved { position: over }, &mut host);
    app.handle(redraw(), &mut host);
    assert!(matches!(app.last_error(), Some(UiError::Paint(_))));
    assert_eq!(app.runtime().unpainted_buffer(), (0, cap), "vẽ lỗi");
    app.post(app.last_scope(), [FlakyMsg::Bad(false)], &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none());
    assert_eq!(app.runtime().unpainted_buffer(), (0, cap), "phục hồi");
}

/// Vết vẽ của oracle (`UiApp::paint_trace`) dùng cùng đầu vào với lần vẽ thật, kể cả số đo chữ của hàng danh sách
/// (`RowTexts`, U-LIST-MEASURE, có từ lần merge `main`): hàng đo bằng host 0,7 em mỗi ký tự, còn đường dự phòng khi
/// thiếu số đo dùng 0,5 em, nên vết thiếu `row_texts` đặt chữ cuối hàng khác chỗ và khác danh sách đã gửi tới host.
#[test]
fn the_paint_trace_of_a_list_matches_the_drawn_frame() {
    #[derive(Debug, Clone, PartialEq)]
    enum RowMsg {
        Pick,
    }
    struct Rows;
    impl Ui for Rows {
        type Msg = RowMsg;
        fn update(&mut self, _: RowMsg) {}
        fn view(&self) -> Element<RowMsg> {
            let items = (0..3)
                .map(|i| {
                    ListItem::new(format!("r{i}"), format!("hàng {i}"), RowMsg::Pick)
                        .secondary("phụ")
                        .trailing(format!("({i})"))
                })
                .collect();
            Element::list(ListView::flat(items))
        }
    }
    let mut host = FakeHost::new();
    host.set_measure(FixedAdvanceMeasure::new(0.7));
    let mut app = UiApp::new(Rows);
    app.handle(resized(Size::new(300.0, 200.0), 1.0), &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    assert!(app.row_texts().measured() > 0, "hàng đo bằng host");
    let drawn = host.take_draw().expect("đã vẽ");
    let (list, trace) = app.paint_trace().expect("vẽ lại khung");
    assert_eq!(list, drawn, "lần vẽ lại khác khung đã vẽ");
    assert_eq!(
        trace_mismatch(&drawn, &trace),
        None,
        "vết vẽ khác khung đã vẽ"
    );
}

// ---------------------------------------------------------------------------------------------
// Mốc so lấy từ khung đã chốt, qua các đường lỗi dựng khung (Codex u-r2-r2 #1)
// ---------------------------------------------------------------------------------------------

/// Loại lỗi của khung vừa vẽ.
fn error_kind<A: Ui>(app: &UiApp<A>) -> &'static str
where
    A::Msg: Clone + 'static,
{
    match app.last_error() {
        None => "none",
        Some(UiError::Reconcile(_)) => "reconcile",
        Some(UiError::Layout(_)) => "layout",
        Some(UiError::Paint(_)) => "paint",
        Some(_) => "khác",
    }
}

impl Hand {
    /// Một khung có thể lỗi khi dựng: kiểm loại lỗi của nó.
    #[track_caller]
    fn frame_with_error(&mut self, step: &str, error: &str) {
        self.app.handle(redraw(), &mut self.host);
        assert_eq!(error_kind(&self.app), error, "{step}: last_error");
    }

    /// Đổi cây (có thể làm `view` hỏng) mà chưa vẽ.
    fn post_spec(&mut self, f: impl FnOnce(&mut Spec)) {
        f(&mut self.spec);
        self.app.post(
            self.app.last_scope(),
            [Msg::Set(Box::new(self.spec.clone()))],
            &mut self.host,
        );
    }
}

/// Mỗi trường mốc của bit môi trường lấy từ khung **đã chốt** (layout đã áp, cây đã dựng), không từ đầu vào mà lần dựng
/// vừa từ chối. Ca tính tay: mỗi khung kiểm `last_error`, bit từng nút và bộ đếm; khung vẽ cây dự phòng mà đầu vào vẽ
/// không đổi thì gửi **đúng** danh sách của khung trước (nên bit rỗng là chính xác).
///
/// Bất biến "layout cũ không chốt mốc" (Codex u-r2-r4 #1): khung **đầu** vẽ cây dự phòng (A1, B1, C1, D1, E1, F1, G1) so
/// với khung đã chốt trước nó; nó không chốt gì, nên mọi khung sau (khung dự phòng tiếp theo F2, và khung áp được layout:
/// A2, B2, C2, D2, E2, F3, G2) mang `FRESH` ×13; khung kế của khung áp được layout và vẽ thành công so với nó (B3, C3).
#[test]
fn baselines_come_from_the_committed_frame_across_build_errors() {
    let b = root().keyed_child(Key::new("k1"));
    let scroll = pos(root(), 2);
    let ok = Size::new(320.0, 240.0);
    let bad = Size::new(2.0e7, 240.0);
    let spec = hand_tree();
    let mut host = FakeHost::new();
    host.set_measure(FixedAdvanceMeasure::new(0.6));
    let mut h = Hand {
        app: UiApp::new(App {
            spec: spec.clone(),
            dark: false,
        }),
        host,
        spec,
    };
    h.app.handle(resized(ok, 1.0), &mut h.host);
    h.frame_with_error("khung đầu", "none");
    h.expect_all("khung đầu", FRESH);
    let shown = h.host.take_draw().expect("vẽ");
    // `view` hỏng: con đầu trùng khoá với nút (`k1`), `reconcile` lỗi; sửa: bỏ khoá.
    let broken = |s: &mut Spec| s.kids[0].key = Some(1);
    let fixed = |s: &mut Spec| s.kids[0].key = None;

    // A. Viewport bị từ chối rồi trở về kích thước ban đầu: layout không đổi ở cả hai khung. Khung dự phòng so với khung
    //    đã chốt (rỗng) nhưng không chốt, nên khung trở về mang `FRESH` (siêu tập: cùng danh sách vẽ).
    h.app.handle(resized(bad, 1.0), &mut h.host);
    h.frame_with_error("A1 viewport hỏng", "layout");
    h.expect("A1 viewport hỏng", &[], counts(0, 0, 0));
    assert_eq!(
        h.host.take_draw().as_ref(),
        Some(&shown),
        "A1: vẽ cây dự phòng"
    );
    h.app.handle(resized(ok, 1.0), &mut h.host);
    h.frame_with_error("A2 trở về", "none");
    h.expect_all("A2 trở về", FRESH);
    assert_eq!(h.app.frame_stats().nodes_classified, 13);
    assert_eq!(h.host.take_draw().as_ref(), Some(&shown), "A2");

    // B. Viewport bị từ chối cùng tỉ lệ mới: painter dùng tỉ lệ mới (PAINT), layout giữ tỉ lệ cũ; khung layout lại ở tỉ lệ
    //    mới: `FRESH` (khung dự phòng không chốt); khung kế đổi tỉ lệ so với nó.
    h.app.handle(resized(bad, 2.0), &mut h.host);
    h.frame_with_error("B1 viewport hỏng, tỉ lệ 2", "layout");
    h.expect_all("B1 viewport hỏng, tỉ lệ 2", PAINT);
    h.app.handle(resized(ok, 2.0), &mut h.host);
    h.frame_with_error("B2 layout ở tỉ lệ 2", "none");
    h.expect_all("B2 layout ở tỉ lệ 2", FRESH);
    h.app.handle(resized(ok, 1.0), &mut h.host);
    h.frame_with_error("B3 tỉ lệ 1", "none");
    h.expect_all("B3 tỉ lệ 1", LAYOUT_PAINT);
    let shown = h.host.take_draw().expect("vẽ");

    // C. `view` hỏng cùng viewport mới hợp lệ: lần dựng bị từ chối, layout giữ viewport cũ; layout lại do cuộn (trên cây
    //    dự phòng) mới áp viewport mới: `FRESH` toàn cây ở **khung đó** (layout áp được sau khung dự phòng), khung kế rỗng.
    h.post_spec(broken);
    h.app
        .handle(resized(Size::new(300.0, 200.0), 1.0), &mut h.host);
    h.frame_with_error("C1 view hỏng, viewport mới", "reconcile");
    h.expect("C1 view hỏng, viewport mới", &[], counts(0, 0, 0));
    assert_eq!(h.host.take_draw().as_ref(), Some(&shown), "C1");
    let at = h.center(&scroll);
    h.app.handle(
        PlatformEvent::Scroll {
            delta: ScrollDelta::Lines { x: 0.0, y: -3.0 },
            position: at,
        },
        &mut h.host,
    );
    h.frame_with_error("C2 layout lại do cuộn", "none");
    assert_eq!(
        h.app.layout().get(&root()).expect("gốc").rect.size,
        Size::new(300.0, 200.0)
    );
    h.expect_all("C2 layout lại do cuộn", FRESH);
    assert_eq!(h.app.frame_stats().rebuilds, 0, "C2: chỉ layout lại");
    h.post_spec(fixed);
    h.frame_with_error("C3 view sửa", "none");
    h.expect("C3 view sửa", &[], counts(0, 0, 0));
    assert_eq!(h.app.frame_stats().nodes_classified, 13);

    // D. Font đổi khi `view` hỏng: vẽ dùng thế hệ chữ mới (PAINT), layout giữ số đo cũ; dựng lại được thì đo lại.
    h.post_spec(broken);
    h.host.set_measure(FixedAdvanceMeasure::new(0.7));
    h.frame_with_error("D1 view hỏng, font mới", "reconcile");
    h.expect_all("D1 view hỏng, font mới", PAINT);
    h.post_spec(fixed);
    h.frame_with_error("D2 view sửa, đo lại", "none");
    h.expect_all("D2 view sửa, đo lại", FRESH);

    // E. Theme đổi khi `view` hỏng: theme chỉ chốt cùng lần dựng.
    h.post_spec(broken);
    h.app
        .post(h.app.last_scope(), [Msg::Dark(true)], &mut h.host);
    h.frame_with_error("E1 view hỏng, theme mới", "reconcile");
    h.expect("E1 view hỏng, theme mới", &[], counts(0, 0, 0));
    h.post_spec(fixed);
    h.frame_with_error("E2 view sửa", "none");
    h.expect_all("E2 view sửa", FRESH);

    // F. State đổi khi vẽ cây dự phòng: khung dự phòng đầu so với khung đã chốt; nó không chốt, nên khung dự phòng kế
    //    (chỉ vẽ) và khung sửa `view` mang `FRESH`.
    h.post_spec(broken);
    let at = h.center(&b);
    h.app
        .handle(PlatformEvent::PointerMoved { position: at }, &mut h.host);
    h.frame_with_error("F1 view hỏng, hover", "reconcile");
    h.expect(
        "F1 view hỏng, hover",
        &[(b.clone(), PAINT)],
        counts(1, 0, 0),
    );
    h.frame_with_error("F2 chỉ vẽ", "reconcile");
    h.expect_all("F2 chỉ vẽ", FRESH);
    h.post_spec(fixed);
    h.frame_with_error("F3 view sửa", "none");
    h.expect_all("F3 view sửa", FRESH);

    // G. Focus của cửa sổ đổi khi vẽ cây dự phòng: vòng focus của nút đang focus.
    tab(&mut h.app, &mut h.host);
    h.frame_with_error("G0 focus nút", "none");
    assert_eq!(h.app.runtime().focused(), Some(&b));
    h.post_spec(broken);
    h.app
        .handle(PlatformEvent::FocusChanged(false), &mut h.host);
    h.frame_with_error("G1 view hỏng, cửa sổ mất focus", "reconcile");
    h.expect("G1", &[(b, PAINT)], counts(1, 0, 0));
    h.post_spec(fixed);
    h.app.handle(PlatformEvent::FocusChanged(true), &mut h.host);
    h.frame_with_error("G2 view sửa, cửa sổ có focus", "none");
    h.expect_all("G2", FRESH);
}

// ---------------------------------------------------------------------------------------------
// Layout không áp được thì không chốt mốc nào (Codex u-r2-r4 #1)
// ---------------------------------------------------------------------------------------------

/// Viewport bị từ chối, cuộn trên cây dự phòng (độ lệch vào state, layout không áp được), rồi trở về **đúng** viewport ban
/// đầu: khung trở về áp độ lệch đó (hình học đổi) trong khi viewport, tỉ lệ và độ lệch đều bằng giá trị lúc khung dự
/// phòng vẽ. Mỗi khung, kể cả khung dự phòng, qua oracle (`check`, so với khung **đã hiện** ngay trước nó: hình học, lệnh
/// vẽ từng nút và cả danh sách ghép lại so với danh sách đầy đủ). Khung trở về mang `FRESH` trên mọi nút; khung kế rỗng.
#[test]
fn a_frame_drawn_from_a_stale_layout_commits_no_baseline() {
    let scroll = pos(root(), 2);
    let content = pos(scroll.clone(), 0);
    let ok = Size::new(320.0, 240.0);
    let bad = Size::new(2.0e7, 240.0);
    let mut host = FakeHost::new();
    host.set_measure(FixedAdvanceMeasure::new(0.6));
    let mut app = UiApp::new(App {
        spec: hand_tree(),
        dark: false,
    });
    let wheel = |app: &UiApp<App>, y: f32| PlatformEvent::Scroll {
        delta: ScrollDelta::Lines { x: 0.0, y },
        position: center_of(app, &scroll),
    };
    let geometry = |f: &Frame, id: &WidgetId| f.nodes[f.index[id]].geometry.clone();
    app.handle(resized(ok, 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let f0 = capture(&app, &mut host, "khung đầu");

    // 1. Cuộn xuống trên viewport hợp lệ: layout lại, mốc chốt.
    app.handle(wheel(&app, -3.0), &mut host);
    app.handle(redraw(), &mut host);
    let down = app.runtime().scroll_offset(&scroll).expect("độ lệch");
    assert!(down > 0.0, "{down}");
    let f1 = capture(&app, &mut host, "1 cuộn xuống");
    check(&f0, &f1, "1 cuộn xuống", false);

    // 2. Viewport bị từ chối: vẽ cây dự phòng trên layout cũ.
    app.handle(resized(bad, 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let f2 = capture_with(&app, &mut host, "2 viewport hỏng", "layout");
    check(&f1, &f2, "2 viewport hỏng", false);

    // 3. Cuộn lên trên cây dự phòng: độ lệch vào state, `relayout` lỗi ở `check_layout_input`, vẽ vẫn thành công trên
    //    layout cũ (hình học không đổi).
    app.handle(wheel(&app, 3.0), &mut host);
    app.handle(redraw(), &mut host);
    let up = app.runtime().scroll_offset(&scroll).expect("độ lệch");
    assert!(up < down, "{up} < {down}");
    let f3 = capture_with(&app, &mut host, "3 cuộn trên cây dự phòng", "layout");
    check(&f2, &f3, "3 cuộn trên cây dự phòng", false);
    assert_eq!(geometry(&f2, &content), geometry(&f3, &content));

    // 4. Trở về viewport ban đầu: layout áp độ lệch mới, hình học đổi.
    app.handle(resized(ok, 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let f4 = capture(&app, &mut host, "4 trở về viewport ban đầu");
    assert_ne!(
        geometry(&f3, &content),
        geometry(&f4, &content),
        "4: khung trở về phải đổi hình học (ca của Codex u-r2-r4 #1)"
    );
    check(&f3, &f4, "4 trở về viewport ban đầu", false);
    assert!(
        all_bits(&app).iter().all(|(_, bits)| *bits == FRESH),
        "4: {:?}",
        all_bits(&app)
    );
    assert_eq!(app.frame_stats().bit_counts, counts(13, 13, 13));

    // 5. Khung kế: mốc đã chốt ở khung 4.
    app.handle(redraw(), &mut host);
    let f5 = capture(&app, &mut host, "5 sau khi trở về");
    check(&f4, &f5, "5 sau khi trở về", true);
}

// ---------------------------------------------------------------------------------------------
// Focus của cửa sổ là đầu vào của painter canvas (Codex u-r2-r3 #1)
// ---------------------------------------------------------------------------------------------

/// Cột gồm một nút và một canvas mà màu theo focus của **cửa sổ** (`CanvasPaint::window_focused`).
struct WindowCanvas;

impl Ui for WindowCanvas {
    type Msg = FlakyMsg;

    fn update(&mut self, _: FlakyMsg) {}

    fn view(&self) -> Element<FlakyMsg> {
        let canvas = Canvas::new(|p| {
            let shade = if p.window_focused { 0.8 } else { 0.3 };
            let mut list = DisplayList::new();
            list.push_rect(RectPrimitive::new(
                p.rect,
                Color::new(shade, shade, shade, 1.0),
            ));
            list
        });
        Element::column(vec![
            Element::button("nút", FlakyMsg::Press),
            Element::canvas(canvas).height(Length::Fixed(40.0)),
        ])
    }
}

/// Focus của cửa sổ đổi: nút đang giữ focus bàn phím (vòng focus) **và** mọi canvas (painter đọc `window_focused`, khoá
/// đệm của canvas có trường đó) nhận `PAINT`, ở chính khung vẽ giá trị mới; khung kế không đổi gì thì rỗng. Mỗi khung
/// qua oracle: lệnh của canvas đổi thật.
#[test]
fn window_focus_marks_the_focused_node_and_every_canvas() {
    let mut host = FakeHost::new();
    let mut app = UiApp::new(WindowCanvas);
    app.handle(resized(Size::new(200.0, 120.0), 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let button = pos(root(), 0);
    let canvas = pos(root(), 1);
    tab(&mut app, &mut host);
    app.handle(redraw(), &mut host);
    assert_eq!(app.runtime().focused(), Some(&button));
    let mut before = capture(&app, &mut host, "focus nút");
    let at = |f: &Frame| f.index[&canvas];
    for focused in [false, true] {
        let ctx = format!("cửa sổ có focus = {focused}");
        app.handle(PlatformEvent::FocusChanged(focused), &mut host);
        app.handle(redraw(), &mut host);
        let after = capture(&app, &mut host, &ctx);
        assert_ne!(
            before.nodes[at(&before)].parts,
            after.nodes[at(&after)].parts,
            "{ctx}: lệnh của canvas đổi theo focus cửa sổ"
        );
        check(&before, &after, &ctx, false);
        assert_eq!(
            dirty(&app),
            vec![(button.clone(), PAINT), (canvas.clone(), PAINT)],
            "{ctx}"
        );
        assert_eq!(app.frame_stats().bit_counts, counts(2, 0, 0), "{ctx}");
        app.handle(redraw(), &mut host);
        let still = capture(&app, &mut host, &format!("sau {ctx}"));
        check(&after, &still, &format!("sau {ctx}"), true);
        before = still;
    }
}

// ---------------------------------------------------------------------------------------------
// Nguồn vẽ của khung chữ, ngoài `WidgetState` (Codex u-r2-r1 #2)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum FieldMsg {
    Change(String),
    Width(f32),
}

/// Một ô nhập rộng `width` trên một nhãn.
struct Field {
    value: String,
    width: f32,
}

impl Ui for Field {
    type Msg = FieldMsg;

    fn update(&mut self, msg: FieldMsg) {
        match msg {
            FieldMsg::Change(value) => self.value = value,
            FieldMsg::Width(width) => self.width = width,
        }
    }

    fn view(&self) -> Element<FieldMsg> {
        Element::column(vec![
            Element::text_input(TextInput::new(self.value.clone(), FieldMsg::Change))
                .width(Length::Fixed(self.width)),
            Element::label("nhãn"),
        ])
    }
}

fn text_scroll(app: &UiApp<Field>, id: &WidgetId) -> f32 {
    app.runtime().state(id).expect("ô có state").text_scroll_x
}

/// Độ lệch cuộn ngang và pha nhấp nháy của con trỏ là đầu vào của lần vẽ ô nhập nằm trong **khung chữ** của lần vẽ đó
/// (độ lệch chỉ được ghi vào state sau khi vẽ). Bit `PAINT` của chúng thuộc **chính** khung vẽ giá trị mới: không muộn
/// một khung, không thừa ở khung kế.
#[test]
fn text_frame_sources_mark_the_frame_that_paints_them() {
    let mut host = FakeHost::new();
    let mut app = UiApp::new(Field {
        value: String::new(),
        width: 80.0,
    });
    app.handle(resized(Size::new(320.0, 120.0), 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let input = pos(root(), 0);
    tab(&mut app, &mut host);
    app.handle(redraw(), &mut host);
    assert_eq!(app.runtime().focused(), Some(&input));
    let f0 = capture(&app, &mut host, "focus");

    // 1. Gõ chuỗi dài hơn ô: con trỏ ra ngoài vùng nhìn, khung chọn độ lệch cuộn mới (và chữ đổi: PAINT). Ô vừa đổi
    //    state lúc chốt bit vừa đổi độ lệch sau khi vẽ: một mục, một lần chép thành mốc (Codex u-r2-r4 #3).
    let copies = app.runtime().painted_copies();
    app.handle(
        PlatformEvent::TextInput("abcdefghijklmnopqrstuvwxyz".to_owned()),
        &mut host,
    );
    app.handle(redraw(), &mut host);
    let scrolled = text_scroll(&app, &input);
    assert!(scrolled > 0.0, "{scrolled}");
    assert_eq!(
        app.runtime().painted_copies() - copies,
        1,
        "gõ: số lần chép mốc"
    );
    let f1 = capture(&app, &mut host, "gõ");
    check(&f0, &f1, "gõ", false);
    assert_eq!(dirty(&app), vec![(input.clone(), PAINT)]);

    // 2. Khung kế, không đổi gì: độ lệch đã vẽ ở khung trước, không phải nguồn mới.
    app.handle(redraw(), &mut host);
    let f2 = capture(&app, &mut host, "sau khi gõ");
    check(&f1, &f2, "sau khi gõ", true);

    // 3. Ô rộng hơn: chữ và con trỏ giữ nguyên, độ lệch cuộn nhỏ lại: PAINT trên ô ngay khung này (cùng LAYOUT do
    //    bề rộng của phần tử).
    app.post(app.last_scope(), [FieldMsg::Width(160.0)], &mut host);
    app.handle(redraw(), &mut host);
    let wider = text_scroll(&app, &input);
    assert!(wider < scrolled, "{wider} < {scrolled}");
    let f3 = capture(&app, &mut host, "rộng");
    check(&f2, &f3, "rộng", false);
    assert_eq!(dirty(&app), vec![(input.clone(), LAYOUT_PAINT)]);
    app.handle(redraw(), &mut host);
    let f4 = capture(&app, &mut host, "sau khi rộng");
    check(&f3, &f4, "sau khi rộng", true);

    // 4. Nhịp nháy: pha con trỏ đổi, state không đổi: PAINT trên ô ở khung vẽ pha mới, rồi không gì ở khung kế.
    for phase in 0..2 {
        let period = Theme::light().motion.caret_blink;
        for fired in host.advance(period) {
            let event = match fired {
                FiredTimer::Notify(id) => PlatformEvent::Timer(id),
                _ => redraw(),
            };
            app.handle(event, &mut host);
        }
        app.handle(redraw(), &mut host);
        let f5 = capture(&app, &mut host, "nháy");
        check(&f4, &f5, &format!("nháy {phase}"), false);
        assert_eq!(dirty(&app), vec![(input.clone(), PAINT)], "nháy {phase}");
        app.handle(redraw(), &mut host);
        let f6 = capture(&app, &mut host, "sau nháy");
        check(&f5, &f6, &format!("sau nháy {phase}"), true);
    }
}

#[derive(Debug, Clone, PartialEq)]
enum FieldCanvasMsg {
    Change(String),
    Bad(bool),
}

/// Một ô nhập trên một canvas; `bad`: painter của canvas lỗi như ở [`Flaky`] (`PaintError::Clip`, sau khi khung đã dựng).
struct FieldCanvas {
    value: String,
    bad: bool,
}

impl Ui for FieldCanvas {
    type Msg = FieldCanvasMsg;

    fn update(&mut self, msg: FieldCanvasMsg) {
        match msg {
            FieldCanvasMsg::Change(value) => self.value = value,
            FieldCanvasMsg::Bad(bad) => self.bad = bad,
        }
    }

    fn view(&self) -> Element<FieldCanvasMsg> {
        let bad = self.bad;
        let canvas = Canvas::new(move |p| {
            if bad {
                nested(MAX_CLIP_DEPTH, p.rect)
            } else {
                let mut list = DisplayList::new();
                list.push_rect(RectPrimitive::new(p.rect, Color::new(0.2, 0.4, 0.6, 1.0)));
                list
            }
        })
        .paint_key(u64::from(bad));
        Element::column(vec![
            Element::text_input(TextInput::new(self.value.clone(), FieldCanvasMsg::Change))
                .width(Length::Fixed(80.0)),
            Element::canvas(canvas).height(Length::Fixed(40.0)),
        ])
    }
}

/// Khung chữ đã vẽ chỉ chốt cùng lần vẽ thành công (bảng "Trường mốc", `UiApp::text_frames`): ô nhập đã vẽ có khung, rồi
/// canvas cùng cây làm vẽ lỗi: khung chữ bị xoá ở **chính** lần lỗi (danh sách rỗng tới host); khung phục hồi có lại khung
/// chữ và mọi nút `FRESH`; khung kế, đầu vào giữ nguyên, bit rỗng (oracle, `exact_none`).
#[test]
fn a_failed_paint_drops_the_painted_text_frames() {
    let mut host = FakeHost::new();
    let mut app = UiApp::new(FieldCanvas {
        value: String::new(),
        bad: false,
    });
    app.handle(resized(Size::new(320.0, 120.0), 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let input = pos(root(), 0);
    tab(&mut app, &mut host);
    app.handle(redraw(), &mut host);
    assert_eq!(app.runtime().focused(), Some(&input));
    app.handle(
        PlatformEvent::TextInput("abcdefghijklmnopqrstuvwxyz".to_owned()),
        &mut host,
    );
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    assert!(app.text_frames().get(&input).is_some(), "ô đã vẽ có khung");
    let scrolled = app.runtime().state(&input).expect("state").text_scroll_x;
    assert!(scrolled > 0.0, "{scrolled}");
    host.take_draw();

    // Vẽ lỗi: không còn khung chữ nào (cũng không có khung chờ của lần lỗi).
    app.post(app.last_scope(), [FieldCanvasMsg::Bad(true)], &mut host);
    app.handle(redraw(), &mut host);
    assert!(
        matches!(app.last_error(), Some(UiError::Paint(_))),
        "{:?}",
        app.last_error()
    );
    assert_eq!(app.text_frames().iter().count(), 0, "vẽ lỗi xoá khung chữ");
    assert!(
        host.take_draw()
            .is_some_and(|list| list == DisplayList::new()),
        "vẽ lỗi gửi danh sách rỗng"
    );

    // Phục hồi: khung chữ có lại, mọi nút FRESH.
    app.post(app.last_scope(), [FieldCanvasMsg::Bad(false)], &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    assert!(
        app.text_frames().get(&input).is_some(),
        "khung chữ phục hồi"
    );
    let all = all_bits(&app);
    assert_eq!(all.len(), 3, "{all:?}");
    assert!(
        all.iter().all(|(_, bits)| *bits == FRESH),
        "khung phục hồi: {all:?}"
    );
    let f1 = capture(&app, &mut host, "phục hồi");

    // Khung kế, đầu vào giữ nguyên: không bit.
    app.handle(redraw(), &mut host);
    let f2 = capture(&app, &mut host, "sau phục hồi");
    check(&f1, &f2, "sau phục hồi", true);
}

// ---------------------------------------------------------------------------------------------
// Ô nhiều dòng (`TextArea`): khung vùng và state ghi sau khi vẽ
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum NoteMsg {
    Change(String),
    Rows(usize),
    Width(f32),
    Bad(bool),
    Press,
    Noop,
}

/// Cột gồm một ô nhiều dòng (`rows` dòng cố định, rộng `width`), một nút và một canvas; `bad`: painter của canvas lỗi như
/// ở [`Flaky`] (`PaintError::Clip`, sau khi khung đã dựng).
struct Note {
    value: String,
    rows: usize,
    width: f32,
    wrap: Wrap,
    bad: bool,
}

impl Note {
    fn new(wrap: Wrap) -> Self {
        Self {
            value: String::new(),
            rows: 3,
            width: 200.0,
            wrap,
            bad: false,
        }
    }
}

impl Ui for Note {
    type Msg = NoteMsg;

    fn update(&mut self, msg: NoteMsg) {
        match msg {
            NoteMsg::Change(value) => self.value = value,
            NoteMsg::Rows(rows) => self.rows = rows,
            NoteMsg::Width(width) => self.width = width,
            NoteMsg::Bad(bad) => self.bad = bad,
            NoteMsg::Press | NoteMsg::Noop => {}
        }
    }

    fn view(&self) -> Element<NoteMsg> {
        let bad = self.bad;
        let canvas = Canvas::new(move |p| {
            if bad {
                nested(MAX_CLIP_DEPTH, p.rect)
            } else {
                let mut list = DisplayList::new();
                list.push_rect(RectPrimitive::new(p.rect, Color::new(0.2, 0.4, 0.6, 1.0)));
                list
            }
        })
        .paint_key(u64::from(bad));
        let area = TextArea::new(self.value.clone(), NoteMsg::Change)
            .wrap(self.wrap)
            .rows(self.rows, self.rows);
        Element::column(vec![
            Element::text_area(area).width(Length::Fixed(self.width)),
            Element::button("nút", NoteMsg::Press),
            Element::canvas(canvas).height(Length::Fixed(30.0)),
        ])
    }
}

fn area_id() -> WidgetId {
    pos(root(), 0)
}

/// Nhấn rồi nhả phím `key` (không phím bổ trợ).
fn key_events(key: NamedKey) -> [PlatformEvent; 2] {
    [ButtonState::Pressed, ButtonState::Released]
        .map(|state| PlatformEvent::key(InputKey::Named(key), state, false, Modifiers::default()))
}

/// Độ lệch cuộn (ngang, dọc) trong state của ô.
fn area_scroll(app: &UiApp<Note>) -> (f32, f32) {
    let s = app.runtime().state(&area_id()).expect("ô có state");
    (s.text_scroll_x, s.text_scroll_y)
}

/// Con lăn dọc `y` dòng (`y > 0`: lên) ở tâm ô.
fn area_wheel(app: &UiApp<Note>, y: f32) -> PlatformEvent {
    PlatformEvent::Scroll {
        delta: ScrollDelta::Lines { x: 0.0, y },
        position: center_of(app, &area_id()),
    }
}

/// Gõ `lines` dòng (Enter giữa các dòng) vào ô đang focus, chưa vẽ.
fn type_lines(app: &mut UiApp<Note>, host: &mut FakeHost, lines: usize) {
    for i in 0..lines {
        if i > 0 {
            for event in key_events(NamedKey::Enter) {
                app.handle(event, host);
            }
        }
        app.handle(PlatformEvent::TextInput(format!("dòng {i}")), host);
    }
}

/// Viewport của các ca `Note`: đủ cao cho ô 13 dòng, nút và canvas.
fn note_viewport() -> Size {
    Size::new(320.0, 480.0)
}

/// Ô `Note` đã vẽ và được focus bằng Tab, khung đã vẽ cuối.
fn focused_note(wrap: Wrap, host: &mut FakeHost) -> (UiApp<Note>, Frame) {
    let mut app = UiApp::new(Note::new(wrap));
    app.handle(resized(note_viewport(), 1.0), host);
    app.handle(redraw(), host);
    tab(&mut app, host);
    app.handle(redraw(), host);
    assert_eq!(app.runtime().focused(), Some(&area_id()));
    let f = capture(&app, host, "focus ô");
    (app, f)
}

/// Bit của ô là `PAINT` (có thể kèm bit khác) và không nút nào khác có bit.
#[track_caller]
fn only_area_paints(app: &UiApp<Note>, step: &str) {
    let dirty = dirty(app);
    assert!(
        dirty.len() == 1 && dirty[0].0 == area_id() && dirty[0].1.contains(PAINT),
        "{step}: {dirty:?}"
    );
}

/// Một khung của các ca nguồn vẽ của khung vùng: vẽ (không lỗi, đúng **một** lần chép mốc), oracle (`check`) so với
/// `before`, chỉ ô có bit và có `PAINT`; rồi khung kế, không đổi gì: rỗng (`exact_none`), thành `before` mới.
#[track_caller]
fn area_paint_step(app: &mut UiApp<Note>, host: &mut FakeHost, before: &mut Frame, name: &str) {
    let copies = app.runtime().painted_copies();
    app.handle(redraw(), host);
    assert!(app.last_error().is_none(), "{name}: {:?}", app.last_error());
    assert_eq!(
        app.runtime().painted_copies() - copies,
        1,
        "{name}: số lần chép mốc"
    );
    let after = capture(app, host, name);
    check(before, &after, name, false);
    only_area_paints(app, name);
    // Khung kế, không đổi gì: rỗng.
    app.handle(redraw(), host);
    let still = capture(app, host, &format!("sau {name}"));
    check(&after, &still, &format!("sau {name}"), true);
    *before = still;
}

/// Độ lệch cuộn dọc/ngang mà khung vùng chọn, khoá con trỏ đã đưa vào tầm nhìn và pha nhấp nháy là đầu vào của lần vẽ ô
/// nhiều dòng nằm ngoài state lúc chốt bit (độ lệch và khoá chỉ được ghi vào state **sau** khi vẽ, bởi
/// `commit_text_frames`). Bit `PAINT` của chúng thuộc **chính** khung vẽ giá trị mới (khung vùng của lần vẽ đó,
/// `AreaFrame::differs_outside_state`), không muộn, không thừa ở khung kế (lần ghi sau vẽ vào thẳng mốc: `unpainted`);
/// mỗi khung chép state của ô thành mốc đúng một lần. Mỗi khung qua oracle (`check`).
#[test]
fn area_frame_sources_mark_the_frame_that_paints_them() {
    let area = area_id();
    let mut host = FakeHost::new();
    let (mut app, f0) = focused_note(Wrap::Word, &mut host);
    // Khung kế của lần focus: khoá con trỏ đưa vào tầm nhìn (ghi sau khi vẽ) đã là mốc.
    app.handle(redraw(), &mut host);
    let mut before = capture(&app, &mut host, "sau focus");
    check(&f0, &before, "sau focus", true);

    // 1. Gõ 12 dòng vào ô ba dòng: con trỏ ra dưới vùng nhìn, khung chọn độ lệch dọc mới. Ô đổi state lúc chốt bit **và**
    //    đổi độ lệch, khoá con trỏ sau khi vẽ: một mục, một lần chép.
    type_lines(&mut app, &mut host, 12);
    area_paint_step(&mut app, &mut host, &mut before, "gõ");
    let (_, typed) = area_scroll(&app);
    assert!(typed > 0.0, "{typed}");

    // 2. Con trỏ lên 11 dòng (về dòng đầu): con trỏ ra trên vùng nhìn, khung đưa nó vào tầm nhìn: độ lệch về 0.
    for _ in 0..11 {
        for event in key_events(NamedKey::ArrowUp) {
            app.handle(event, &mut host);
        }
    }
    area_paint_step(&mut app, &mut host, &mut before, "con trỏ lên");
    assert_eq!(area_scroll(&app).1.to_bits(), 0.0f32.to_bits());

    // 3. Con lăn xuống một dòng (sự kiện, `set_text_scroll_y` **trước** khi vẽ): một lần chép dù nút có mục từ setter.
    app.handle(area_wheel(&app, -1.0), &mut host);
    area_paint_step(&mut app, &mut host, &mut before, "con lăn");
    let (_, wheeled) = area_scroll(&app);
    assert!(wheeled > 0.0, "{wheeled}");

    // 4. Ô cao 13 dòng: nội dung vừa vùng nhìn, độ lệch dọc kẹp về 0 ở **khung này**. State của ô không đổi lúc chốt bit
    //    (số dòng chỉ cho `LAYOUT`), nên `PAINT` chỉ đến từ khung vùng, và lần ghi độ lệch sau khi vẽ là mục duy nhất.
    app.post(app.last_scope(), [NoteMsg::Rows(13)], &mut host);
    area_paint_step(&mut app, &mut host, &mut before, "ô cao hơn");
    assert_eq!(area_scroll(&app).1.to_bits(), 0.0f32.to_bits());

    // 5. Hai nhịp nháy: pha con trỏ đổi, state không đổi: `PAINT` trên ô ở khung vẽ pha mới, không chép mốc nào.
    for phase in 0..2 {
        let name = format!("nháy {phase}");
        let period = Theme::light().motion.caret_blink;
        for fired in host.advance(period) {
            if let FiredTimer::Notify(id) = fired {
                app.handle(PlatformEvent::Timer(id), &mut host);
            }
        }
        let copies = app.runtime().painted_copies();
        app.handle(redraw(), &mut host);
        assert_eq!(app.runtime().painted_copies(), copies, "{name}");
        let after = capture(&app, &mut host, &name);
        check(&before, &after, &name, false);
        assert_eq!(dirty(&app), vec![(area.clone(), PAINT)], "{name}");
        app.handle(redraw(), &mut host);
        let still = capture(&app, &mut host, &format!("sau {name}"));
        check(&after, &still, &format!("sau {name}"), true);
        before = still;
    }
}

/// Như `area_frame_sources_mark_the_frame_that_paints_them`, theo chiều **ngang** (Codex u-r2-r5 #3): ô `Wrap::None`
/// rộng 200, một dòng 30 ký tự (210 dp với bản đo giả 0,5 em, chữ 14) dài hơn vùng nội dung. Gõ dòng đó: khung chọn độ
/// lệch ngang > 0 (dọc giữ 0). Ô rộng 300: dòng vừa vùng nhìn, độ lệch ngang kẹp về 0 ở **khung này**; state của ô không
/// đổi lúc chốt bit (bề rộng chỉ cho `LAYOUT`) và độ lệch dọc, pha nháy giữ nguyên, nên `PAINT` chỉ đến từ phép so độ lệch
/// ngang của `AreaFrame::differs_outside_state`; khung kế rỗng. Mỗi khung qua oracle (`check`).
#[test]
fn area_horizontal_scroll_marks_the_frame_that_paints_it() {
    let mut host = FakeHost::new();
    let (mut app, f0) = focused_note(Wrap::None, &mut host);
    app.handle(redraw(), &mut host);
    let mut before = capture(&app, &mut host, "sau focus");
    check(&f0, &before, "sau focus", true);

    // 1. Gõ một dòng dài hơn ô (con trỏ ở cuối dòng): độ lệch ngang > 0, dọc 0.
    app.handle(PlatformEvent::TextInput("x".repeat(30)), &mut host);
    area_paint_step(&mut app, &mut host, &mut before, "gõ dòng dài");
    let (typed, y) = area_scroll(&app);
    assert!(typed > 0.0, "{typed}");
    assert_eq!(y.to_bits(), 0.0f32.to_bits());

    // 2. Ô rộng hơn dòng: độ lệch ngang kẹp về 0 chỉ trong khung vùng của khung này.
    app.post(app.last_scope(), [NoteMsg::Width(300.0)], &mut host);
    area_paint_step(&mut app, &mut host, &mut before, "ô rộng hơn");
    let (x, y) = area_scroll(&app);
    assert_eq!(
        (x.to_bits(), y.to_bits()),
        (0.0f32.to_bits(), 0.0f32.to_bits()),
        "({x}, {y})"
    );
}

/// Hợp đồng của các setter ghi mục `unpainted` (`set_text_scroll_x`, `set_text_scroll_y`, `set_area_caret`), ở mức
/// runtime, mỗi setter riêng: ghi **sau** chốt bit (như `commit_text_frames`) thì giá trị thành mốc cùng lần chốt mốc (khung
/// kế rỗng); ghi **trước** chốt bit (sự kiện) thì khung đó có `PAINT`, vẽ lỗi (`discard_painted`) giữ mốc nên khung sau vẫn
/// `PAINT`; ghi cả trước lẫn sau chốt bit trong một khung: một mục, một lần chép.
#[test]
fn state_written_after_the_seal_becomes_the_painted_baseline() {
    /// Ghi lần thứ `n` (giá trị khác lần trước) qua một setter.
    type Write = fn(&mut UiRuntime, &WidgetId, u16) -> bool;
    fn scroll_x(rt: &mut UiRuntime, id: &WidgetId, n: u16) -> bool {
        rt.set_text_scroll_x(id, f32::from(n))
    }
    fn scroll_y(rt: &mut UiRuntime, id: &WidgetId, n: u16) -> bool {
        rt.set_text_scroll_y(id, f32::from(n))
    }
    fn area_caret(rt: &mut UiRuntime, id: &WidgetId, n: u16) -> bool {
        let caret = if n.is_multiple_of(2) {
            AreaCaret::default()
        } else {
            AreaCaret::default().with_revealed_for_test()
        };
        rt.set_area_caret(id, caret)
    }
    let tree: Element<NoteMsg> = Element::column(vec![Element::text_area(TextArea::new(
        "a\nb",
        NoteMsg::Change,
    ))]);
    let id = area_id();
    let mut rt = UiRuntime::new();
    rt.reconcile(&tree).expect("cây hợp lệ");
    let node = rt.node_id(&id).expect("ô có nút");
    rt.seal_frame_bits(FRESH, true);
    rt.commit_painted();
    let seal = |rt: &mut UiRuntime| {
        rt.begin_frame_bits();
        rt.seal_frame_bits(NONE, false);
        rt.invalidation(node)
    };
    let writes: [(&str, Write); 3] = [
        ("text_scroll_x", scroll_x),
        ("text_scroll_y", scroll_y),
        ("area_caret", area_caret),
    ];
    let mut count = 0u16;
    let mut next = || {
        count += 1;
        count
    };
    for (name, write) in writes {
        // Sau chốt bit.
        assert_eq!(seal(&mut rt), NONE, "{name}: mở đầu");
        let copies = rt.painted_copies();
        assert!(write(&mut rt, &id, next()), "{name}: đổi");
        rt.commit_painted();
        assert_eq!(rt.painted_copies() - copies, 1, "{name}: sau chốt bit");
        assert_eq!(seal(&mut rt), NONE, "{name}: ghi sau chốt bit là mốc");
        rt.commit_painted();
        // Trước chốt bit, rồi vẽ lỗi.
        assert!(write(&mut rt, &id, next()), "{name}: đổi");
        assert_eq!(seal(&mut rt), PAINT, "{name}: ghi trước chốt bit");
        rt.discard_painted();
        assert_eq!(seal(&mut rt), PAINT, "{name}: vẽ lỗi giữ mốc");
        let copies = rt.painted_copies();
        rt.commit_painted();
        assert_eq!(rt.painted_copies() - copies, 1, "{name}: sau vẽ lỗi");
        assert_eq!(seal(&mut rt), NONE, "{name}: sau chốt");
        rt.commit_painted();
        // Trước **và** sau chốt bit trong một khung.
        assert!(write(&mut rt, &id, next()), "{name}: đổi");
        assert_eq!(seal(&mut rt), PAINT, "{name}: hai lần ghi");
        assert!(write(&mut rt, &id, next()), "{name}: đổi");
        let copies = rt.painted_copies();
        rt.commit_painted();
        assert_eq!(
            rt.painted_copies() - copies,
            1,
            "{name}: hai lần ghi, một mục"
        );
        assert_eq!(seal(&mut rt), NONE, "{name}: hai lần ghi là mốc");
        rt.commit_painted();
        assert_eq!(rt.unpainted_buffer().0, 0, "{name}");
    }
}

/// Host trả số đo hỏng (`NaN`, ±vô cực) cho mọi lần đo chữ và đo con trỏ, kèm sự kiện có số hỏng (con lăn, `Resized`),
/// không đưa được `NaN` vào `WidgetState` qua `UiApp` (Codex ur2-opt2-r1 #1): sau mỗi sự kiện, state của mọi nút bằng chính
/// nó (`PartialEq`: chỉ `NaN` làm sai), và khung cuối không đổi gì có bit rỗng. Cây có mọi widget giữ số trong state:
/// `ScrollView`, `TabBar`, `TextInput`, `TextArea` (cuộn ngang `Wrap::None`; ↑/↓ ghi cột mong muốn).
#[test]
fn a_host_with_broken_measures_puts_no_nan_into_the_state() {
    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Field(String),
        Area(String),
        Pick,
    }
    struct Form {
        field: String,
        area: String,
    }
    impl Ui for Form {
        type Msg = Msg;
        fn update(&mut self, msg: Msg) {
            match msg {
                Msg::Field(v) => self.field = v,
                Msg::Area(v) => self.area = v,
                Msg::Pick => {}
            }
        }
        fn view(&self) -> Element<Msg> {
            let tabs = (0..12)
                .map(|i| Tab::new(format!("t{i}"), format!("tab {i}"), Msg::Pick))
                .collect();
            let area = TextArea::new(self.area.clone(), Msg::Area)
                .wrap(Wrap::None)
                .rows(3, 3);
            let mut children = vec![
                Element::tab_bar(TabBar::new(tabs).selected("t9")),
                Element::text_input(TextInput::new(self.field.clone(), Msg::Field)),
                Element::text_area(area),
            ];
            children.extend((0..20).map(|i| Element::label(format!("dòng {i}"))));
            Element::column(vec![
                Element::scroll_view(children).height(Length::Fixed(200.0)),
            ])
        }
    }
    struct Broken(f32);
    impl TextMeasure for Broken {
        fn measure(&mut self, _: &str, _: &TextStyle) -> Size {
            Size::new(self.0, self.0)
        }
    }
    impl CaretMetrics for Broken {
        fn caret_positions(&mut self, _: &str, _: &TextStyle, stops: &[usize]) -> Vec<f32> {
            vec![self.0; stops.len()]
        }
    }
    /// Giao một sự kiện rồi kiểm state của mọi nút.
    fn step(app: &mut UiApp<Form>, host: &mut FakeHost, event: PlatformEvent, ctx: &str) {
        let what = format!("{ctx}: {event:?}");
        app.handle(event, host);
        for id in app.runtime().tree_order() {
            let state = app.runtime().state(&id).expect("có state");
            assert!(*state == state.clone(), "{what}: {id}: {state:?}");
        }
    }
    let scroll = pos(root(), 0);
    let [bar, field, area] = [0, 1, 2].map(|i| pos(scroll.clone(), i));
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for caret_metrics in [false, true] {
            let ctx = format!("số đo {bad}, bản đo con trỏ riêng: {caret_metrics}");
            let mut host = FakeHost::with_measure(Broken(bad));
            if caret_metrics {
                host.set_caret_metrics(Broken(bad));
            }
            let mut app = UiApp::new(Form {
                field: "chữ".into(),
                area: "một\nhai\nba\nbốn\nnăm".into(),
            });
            let window = resized(Size::new(300.0, 400.0), 1.0);
            step(&mut app, &mut host, window.clone(), &ctx);
            step(&mut app, &mut host, redraw(), &ctx);
            assert!(app.last_error().is_none(), "{ctx}: {:?}", app.last_error());
            for target in [&bar, &field, &area] {
                let at = center_of(&app, target);
                for lines in [-1.0, bad, f32::MAX, f32::MIN] {
                    for delta in [
                        ScrollDelta::Lines { x: lines, y: lines },
                        ScrollDelta::Points { x: lines, y: lines },
                    ] {
                        let position = at;
                        let wheel = PlatformEvent::Scroll { delta, position };
                        step(&mut app, &mut host, wheel, &ctx);
                    }
                }
                step(&mut app, &mut host, redraw(), &ctx);
            }
            let mut typed = 0;
            for _ in 0..4 {
                for event in key_events(NamedKey::Tab) {
                    step(&mut app, &mut host, event, &ctx);
                }
                if [&field, &area].contains(&app.runtime().focused().unwrap_or(&scroll)) {
                    typed += 1;
                }
                step(&mut app, &mut host, redraw(), &ctx);
                for key in [NamedKey::ArrowUp, NamedKey::ArrowDown, NamedKey::PageDown] {
                    for event in key_events(key) {
                        step(&mut app, &mut host, event, &ctx);
                    }
                }
                step(
                    &mut app,
                    &mut host,
                    PlatformEvent::TextInput("x".into()),
                    &ctx,
                );
                step(&mut app, &mut host, redraw(), &ctx);
            }
            assert!(typed >= 2, "{ctx}: Tab phải tới cả hai ô");
            step(&mut app, &mut host, resized(Size::new(bad, bad), bad), &ctx);
            step(&mut app, &mut host, redraw(), &ctx);
            step(&mut app, &mut host, window, &ctx);
            step(&mut app, &mut host, redraw(), &ctx);
            step(&mut app, &mut host, redraw(), &ctx);
            assert!(app.last_error().is_none(), "{ctx}: {:?}", app.last_error());
            assert_eq!(dirty(&app), [], "{ctx}: khung không đổi gì");
        }
    }
}

/// Khung vùng đã vẽ chỉ chốt cùng lần vẽ thành công (như `a_failed_paint_drops_the_painted_text_frames`): ô nhiều dòng đã
/// vẽ (sáu dòng, cuộn dọc > 0) có khung; canvas cùng cây làm vẽ lỗi, cùng khung con lăn đổi độ lệch của ô: khung vùng bị
/// xoá ở **chính** lần lỗi, độ lệch đã cuộn còn trong state; phục hồi: khung vùng có lại, mọi nút `FRESH`; khung kế rỗng.
#[test]
fn a_failed_paint_drops_the_painted_area_frames() {
    let area = area_id();
    let mut host = FakeHost::new();
    let (mut app, _) = focused_note(Wrap::Word, &mut host);
    type_lines(&mut app, &mut host, 6);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    assert!(app.area_frames().get(&area).is_some(), "ô đã vẽ có khung");
    let (_, typed) = area_scroll(&app);
    assert!(typed > 0.0, "{typed}");
    host.take_draw();

    // Vẽ lỗi, cùng khung con lăn lên: không còn khung vùng nào (cũng không có khung chờ của lần lỗi).
    app.post(app.last_scope(), [NoteMsg::Bad(true)], &mut host);
    app.handle(area_wheel(&app, 1.0), &mut host);
    app.handle(redraw(), &mut host);
    assert!(
        matches!(app.last_error(), Some(UiError::Paint(_))),
        "{:?}",
        app.last_error()
    );
    assert_eq!(app.area_frames().iter().count(), 0, "vẽ lỗi xoá khung vùng");
    let (_, wheeled) = area_scroll(&app);
    assert!(wheeled < typed, "{wheeled} < {typed}");
    assert!(
        host.take_draw()
            .is_some_and(|list| list == DisplayList::new()),
        "vẽ lỗi gửi danh sách rỗng"
    );

    // Phục hồi: khung vùng có lại, mọi nút FRESH.
    app.post(app.last_scope(), [NoteMsg::Bad(false)], &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    assert!(
        app.area_frames().get(&area).is_some(),
        "khung vùng phục hồi"
    );
    let all = all_bits(&app);
    assert_eq!(all.len(), 4, "{all:?}");
    assert!(
        all.iter().all(|(_, bits)| *bits == FRESH),
        "khung phục hồi: {all:?}"
    );
    let f1 = capture(&app, &mut host, "phục hồi");

    // Khung kế, đầu vào giữ nguyên: không bit.
    app.handle(redraw(), &mut host);
    let f2 = capture(&app, &mut host, "sau phục hồi");
    check(&f1, &f2, "sau phục hồi", true);
}

/// Viewport bị từ chối khi ô nhiều dòng đang cuộn (như `a_frame_drawn_from_a_stale_layout_commits_no_baseline`): trên cây
/// dự phòng, con lăn và con trỏ lên đổi độ lệch dọc của ô (khung vùng dựng trên layout cũ, vẽ thành công, độ lệch và khoá
/// con trỏ được ghi sau khi vẽ) nhưng không chốt mốc nào; trở về đúng viewport cũ: `FRESH` trên mọi nút; khung kế rỗng.
/// Mọi khung, kể cả khung dự phòng, qua oracle.
#[test]
fn an_area_drawn_from_a_stale_layout_commits_no_baseline() {
    let ok = Size::new(320.0, 240.0);
    let bad = Size::new(2.0e7, 240.0);
    let mut host = FakeHost::new();
    let (mut app, _) = focused_note(Wrap::None, &mut host);
    type_lines(&mut app, &mut host, 6);
    app.handle(redraw(), &mut host);
    let f0 = capture(&app, &mut host, "gõ");
    let (_, typed) = area_scroll(&app);
    assert!(typed > 0.0, "{typed}");

    // 1. Viewport bị từ chối: khung dự phòng.
    app.handle(resized(bad, 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let f1 = capture_with(&app, &mut host, "1 viewport hỏng", "layout");
    check(&f0, &f1, "1 viewport hỏng", false);

    // 2. Con lăn lên trên cây dự phòng (trước khi vẽ), rồi con trỏ lên bốn dòng (khung vùng đưa con trỏ vào tầm nhìn,
    //    ghi sau khi vẽ): vẽ thành công trên layout cũ, không chốt.
    app.handle(area_wheel(&app, 1.0), &mut host);
    for _ in 0..4 {
        for event in key_events(NamedKey::ArrowUp) {
            app.handle(event, &mut host);
        }
    }
    app.handle(redraw(), &mut host);
    let (_, stale) = area_scroll(&app);
    assert!(stale < typed, "{stale} < {typed}");
    let f2 = capture_with(&app, &mut host, "2 cuộn trên cây dự phòng", "layout");
    check(&f1, &f2, "2 cuộn trên cây dự phòng", false);
    assert!(
        all_bits(&app).iter().all(|(_, bits)| *bits == FRESH),
        "2: khung dự phòng thứ hai {:?}",
        all_bits(&app)
    );

    // 3. Trở về viewport ban đầu: layout áp được, mọi nút FRESH.
    app.handle(resized(ok, 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let f3 = capture(&app, &mut host, "3 trở về");
    check(&f2, &f3, "3 trở về", false);
    assert!(
        all_bits(&app).iter().all(|(_, bits)| *bits == FRESH),
        "3: {:?}",
        all_bits(&app)
    );

    // 4. Khung kế: mốc đã chốt ở khung 3.
    app.handle(redraw(), &mut host);
    let f4 = capture(&app, &mut host, "4 sau khi trở về");
    check(&f3, &f4, "4 sau khi trở về", true);
}

/// Nhãn của đột biến "viewport bị từ chối rồi trở về" trong fuzz ô nhiều dòng.
const AREA_STALE: &str = "viewport bị từ chối";

/// Fuzz của ô nhiều dòng (cây cố định: ô, nút, canvas; cây thử của fuzz chung không có ô soạn thảo): mỗi bước một nhóm sự
/// kiện ngẫu nhiên (gõ, Enter, phím con trỏ, con lăn trên ô, nhịp nháy, đổi số dòng hay bề rộng của ô, Tab, focus cửa sổ,
/// viewport, viewport bị từ chối rồi trở về, dựng lại cây y hệt, chỉ vẽ), mọi khung qua oracle (a), (a'); sau mỗi bước
/// một khung chỉ vẽ phải có bit rỗng **chính xác** (không bit muộn từ state ghi sau khi vẽ).
#[test]
fn area_bits_cover_the_minimal_bits_of_random_edits() {
    let mut seen: HashMap<&'static str, (usize, usize)> = HashMap::new();
    let mut frames = 0usize;
    for seed in 0..24u64 {
        let mut rng = Rng(9_000 + seed);
        let wrap = [Wrap::Word, Wrap::None, Wrap::Anywhere][rng.below(3)];
        let mut host = FakeHost::new();
        let (mut app, mut f0) = focused_note(wrap, &mut host);
        let mut size = note_viewport();
        let mut rows = 3usize;
        let mut width = 200.0f32;
        let mut window_focused = true;
        for step in 0..30 {
            let mut batches: Vec<(Vec<PlatformEvent>, bool)> = Vec::new();
            let mut failing = 0usize;
            let label = match rng.below(14) {
                0 | 1 => {
                    let text = ["ab", "x y z", "một câu khá dài để ngắt dòng", "é"][rng.below(4)];
                    batches.push((vec![PlatformEvent::TextInput(text.to_owned())], false));
                    "gõ"
                }
                2 => {
                    batches.push((key_events(NamedKey::Enter).to_vec(), false));
                    "Enter"
                }
                3 | 4 => {
                    let key = [
                        NamedKey::ArrowUp,
                        NamedKey::ArrowDown,
                        NamedKey::ArrowLeft,
                        NamedKey::ArrowRight,
                        NamedKey::Home,
                        NamedKey::End,
                        NamedKey::PageUp,
                        NamedKey::PageDown,
                    ][rng.below(8)];
                    let mut events = Vec::new();
                    for _ in 0..1 + rng.below(3) {
                        events.extend(key_events(key));
                    }
                    batches.push((events, false));
                    "con trỏ"
                }
                5 => {
                    let sign = if rng.chance(50) { 1.0 } else { -1.0 };
                    let y = sign * (1 + rng.below(3)) as f32;
                    batches.push((vec![area_wheel(&app, y)], false));
                    "con lăn"
                }
                6 => {
                    for fired in host.advance(Theme::light().motion.caret_blink) {
                        if let FiredTimer::Notify(id) = fired {
                            app.handle(PlatformEvent::Timer(id), &mut host);
                        }
                    }
                    batches.push((Vec::new(), false));
                    "nháy"
                }
                7 => {
                    rows = other(&[2, 3, 5], rows, &mut rng);
                    app.post(app.last_scope(), [NoteMsg::Rows(rows)], &mut host);
                    batches.push((Vec::new(), false));
                    "số dòng"
                }
                8 => {
                    width = other(&[120.0, 200.0, 280.0], width, &mut rng);
                    app.post(app.last_scope(), [NoteMsg::Width(width)], &mut host);
                    batches.push((Vec::new(), false));
                    "bề rộng"
                }
                9 => {
                    let mut events = key_events(NamedKey::Tab).to_vec();
                    if rng.chance(50) {
                        events.extend(key_events(NamedKey::Tab));
                    }
                    batches.push((events, false));
                    "focus"
                }
                10 => {
                    window_focused = !window_focused;
                    batches.push((vec![PlatformEvent::FocusChanged(window_focused)], false));
                    "window focus"
                }
                11 => {
                    size = other(
                        &[
                            note_viewport(),
                            Size::new(200.0, 300.0),
                            Size::new(480.0, 160.0),
                        ],
                        size,
                        &mut rng,
                    );
                    batches.push((vec![resized(size, 1.0)], false));
                    "viewport"
                }
                12 => {
                    // Viewport bị từ chối, 0–2 khung dự phòng nữa, mỗi khung dự phòng có thể kèm con lăn, phím con trỏ
                    // hay gõ (state của ô đổi trên layout cũ), rồi trở về đúng viewport cũ.
                    let mut stale = vec![vec![resized(Size::new(2.0e7, size.height), 1.0)]];
                    for _ in 0..rng.below(3) {
                        stale.push(Vec::new());
                    }
                    for events in &mut stale {
                        if rng.chance(75) {
                            match rng.below(3) {
                                0 => events.push(area_wheel(
                                    &app,
                                    if rng.chance(50) { 1.0 } else { -1.0 },
                                )),
                                1 => events.extend(key_events(
                                    [NamedKey::ArrowUp, NamedKey::ArrowDown][rng.below(2)],
                                )),
                                _ => events.push(PlatformEvent::TextInput("q".to_owned())),
                            }
                        }
                    }
                    failing = stale.len();
                    batches.extend(stale.into_iter().map(|events| (events, false)));
                    batches.push((vec![resized(size, 1.0)], false));
                    AREA_STALE
                }
                13 if rng.chance(50) => {
                    app.post(app.last_scope(), [NoteMsg::Noop], &mut host);
                    batches.push((Vec::new(), true));
                    "noop"
                }
                _ => {
                    batches.push((Vec::new(), true));
                    "redraw"
                }
            };
            let last = batches.len() - 1;
            for (k, (events, exact_none)) in batches.into_iter().enumerate() {
                for event in events {
                    app.handle(event, &mut host);
                }
                app.handle(redraw(), &mut host);
                let ctx = format!("seed {seed} bước {step} ({label}, khung {k})");
                let error = if k < failing { "layout" } else { "none" };
                let f1 = capture_with(&app, &mut host, &ctx, error);
                check(&f0, &f1, &ctx, exact_none);
                if label == AREA_STALE && k == last {
                    assert!(
                        f1.nodes.iter().all(|n| n.bits == FRESH),
                        "{ctx}: khung trở về"
                    );
                }
                let changed = f1.nodes.iter().any(|n| !n.bits.is_empty());
                let entry = seen.entry(label).or_default();
                entry.0 += 1;
                entry.1 += usize::from(changed);
                frames += 1;
                f0 = f1;
            }
            // Khung kế, không đổi gì: rỗng chính xác (state ghi sau khi vẽ đã là mốc).
            app.handle(redraw(), &mut host);
            let ctx = format!("seed {seed} bước {step} ({label}, khung kế)");
            let f1 = capture(&app, &mut host, &ctx);
            check(&f0, &f1, &ctx, true);
            frames += 1;
            f0 = f1;
        }
    }
    let mut labels: Vec<_> = seen.iter().collect();
    labels.sort();
    eprintln!("{frames} khung; theo nhóm sự kiện (khung, khung có bit): {labels:?}");
    for label in [
        "gõ",
        "Enter",
        "con trỏ",
        "con lăn",
        "nháy",
        "số dòng",
        "bề rộng",
        "focus",
        "window focus",
        "viewport",
        AREA_STALE,
    ] {
        let (n, with_bits) = seen.get(label).copied().unwrap_or_default();
        assert!(
            with_bits > 0,
            "nhóm `{label}` chưa sinh bit nào ({n} khung)"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Danh sách ảo: khung chỉ layout lại có thể áp cây, và một khung có thể áp hai lần
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum VirtualMsg {
    Select(usize),
    Total(usize),
}

/// Cột gồm một `ScrollView` cao 112 (bốn hàng 28) chứa danh sách ảo, và một nhãn.
struct VirtualApp {
    total: usize,
    selected: Option<usize>,
}

impl Ui for VirtualApp {
    type Msg = VirtualMsg;

    fn update(&mut self, msg: VirtualMsg) {
        match msg {
            VirtualMsg::Select(row) => self.selected = Some(row),
            VirtualMsg::Total(total) => self.total = total,
        }
    }

    fn view(&self) -> Element<VirtualMsg> {
        let selected = self.selected;
        let list = VirtualList::new(
            self.total,
            RowHeight::Fixed(28.0),
            |i| Key::new(format!("h{i}")),
            move |i| VirtualRow::Item {
                item: ListItem::new(format!("h{i}"), format!("hàng {i}"), VirtualMsg::Select(i))
                    .selected(selected == Some(i)),
                header: None,
            },
        )
        .overscan(2)
        .first_selected(selected);
        Element::column(vec![
            Element::scroll_view(vec![Element::virtual_list(list)])
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(112.0)),
            Element::label("chân"),
        ])
    }
}

fn virtual_view() -> WidgetId {
    pos(root(), 0)
}

fn virtual_rows() -> WidgetId {
    pos(virtual_view(), 0)
}

fn virtual_row(i: usize) -> WidgetId {
    virtual_rows().keyed_child(Key::new(format!("h{i}")))
}

fn virtual_app(total: usize) -> (UiApp<VirtualApp>, FakeHost) {
    let mut host = FakeHost::new();
    let mut app = UiApp::new(VirtualApp {
        total,
        selected: None,
    });
    app.handle(resized(Size::new(320.0, 240.0), 1.0), &mut host);
    // Khung đầu dự đoán theo chiều cao cửa sổ; khung dựng lại kế theo vùng nhìn thật của danh sách.
    app.handle(redraw(), &mut host);
    app.post(app.last_scope(), [VirtualMsg::Total(total)], &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    (app, host)
}

fn virtual_wheel(y: f32) -> PlatformEvent {
    PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y },
        position: Point::new(50.0, 50.0),
    }
}

/// Các hàng có node, theo thứ tự.
fn built_rows(app: &UiApp<VirtualApp>) -> Vec<WidgetId> {
    let nodes = app.layout().nodes();
    let rows = virtual_rows();
    nodes
        .iter()
        .filter(|n| n.parent.is_some_and(|p| nodes[p].id == rows))
        .map(|n| n.id.clone())
        .collect()
}

/// Khung chỉ layout lại mà con lăn đưa hàng mới vào vùng nhìn: hàng mới mang đúng `FRESH`, node danh sách `STRUCTURE` (danh
/// sách con đổi), hàng còn lại không có bit nào và được so với cây áp trước (không cấp lại node), hàng ra khỏi dải bị gỡ.
/// Cuộn trong dải đã có thì không áp gì.
#[test]
fn materialization_bits_new_rows_fresh_list_structure_old_rows_retired() {
    let (mut app, mut host) = virtual_app(1_000);
    // Vùng nhìn 0..4 (chạm mép hàng 4 nên tính cả nó), cộng hai hàng: dải 0..7.
    let before: Vec<_> = (0..7).map(virtual_row).collect();
    assert_eq!(built_rows(&app), before);
    let kept_life = app.runtime().generation(&virtual_row(3));

    // Năm hàng: vùng nhìn 5..9, chạm mép hàng 4 và 9, dải 2..12.
    app.handle(virtual_wheel(-140.0), &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    let after: Vec<_> = (2..12).map(virtual_row).collect();
    assert_eq!(built_rows(&app), after);
    let s = app.frame_stats();
    assert_eq!(
        (s.view_calls, s.rebuilds, s.applies, s.layout_passes),
        (0, 0, 1, 1)
    );
    let scroll_bits = app
        .runtime()
        .node_id(&virtual_view())
        .map(|node| app.runtime().invalidation(node))
        .expect("vùng cuộn có nút");
    assert!(scroll_bits.contains(LAYOUT), "độ lệch đổi: {scroll_bits:?}");
    let mut want = vec![(virtual_view(), scroll_bits), (virtual_rows(), STRUCTURE)];
    // Con trỏ của con lăn (y = 50) nay ở trên hàng 6: hover.
    want.push((virtual_row(6), PAINT));
    want.extend((7..12).map(|i| (virtual_row(i), FRESH)));
    assert_eq!(dirty(&app), want);
    // Chỉ danh sách và hàng của nó được áp: danh sách và hàng 2..7 giữ đời, so từng nút; 5 hàng mới cấp, 2 hàng cũ gỡ.
    assert_eq!(
        (s.nodes_classified, s.node_allocs, s.nodes_removed),
        (6, 5, 2)
    );
    assert_eq!(app.runtime().generation(&virtual_row(3)), kept_life);
    for i in 0..2 {
        assert_eq!(app.runtime().node_id(&virtual_row(i)), None, "hàng {i}");
    }

    // Một hàng nữa: vùng nhìn 6..10 còn trong dải 2..12, không áp gì.
    app.handle(virtual_wheel(-28.0), &mut host);
    app.handle(redraw(), &mut host);
    let s = app.frame_stats();
    assert_eq!((s.applies, s.layout_passes, s.nodes_classified), (0, 1, 0));
    assert_eq!(
        dirty(&app),
        [
            (virtual_view(), scroll_bits),
            (virtual_row(6), PAINT),
            (virtual_row(7), PAINT)
        ],
        "chỉ độ lệch và hover đổi"
    );
}

/// Dựng lại (dữ liệu dài thêm) và End trong cùng một khung: lần áp đầu cho node danh sách `LAYOUT` (số hàng đổi), lần hai
/// `STRUCTURE` (dải nhảy tới hàng 999, hàng cuối lúc nhấn phím); khung giữ cả hai, và bộ đếm là tổng của hai lần áp.
#[test]
fn a_frame_with_two_applies_ors_bits_and_counts_both() {
    let (mut app, mut host) = virtual_app(1_000);
    for event in key_events(NamedKey::Tab) {
        app.handle(event, &mut host);
    }
    app.handle(redraw(), &mut host);
    assert_eq!(app.runtime().focused(), Some(&virtual_rows()));
    app.handle(redraw(), &mut host);
    assert_eq!(dirty(&app), []);

    app.post(app.last_scope(), [VirtualMsg::Total(1_200)], &mut host);
    let [press, _] = key_events(NamedKey::End);
    app.handle(press, &mut host);
    app.handle(redraw(), &mut host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    let s = app.frame_stats();
    assert_eq!((s.rebuilds, s.applies, s.layout_passes), (1, 2, 2));
    let rows: Vec<_> = (993..1_003).map(virtual_row).collect();
    assert_eq!(built_rows(&app), rows);
    let bits: HashMap<_, _> = all_bits(&app).into_iter().collect();
    let list = bits[&virtual_rows()];
    assert!(
        list.contains(LAYOUT) && list.contains(STRUCTURE),
        "bit của cả hai lần áp: {list:?}"
    );
    for id in &rows {
        assert_eq!(bits[id], FRESH, "{id}");
    }
    // Lần đầu: gốc, vùng cuộn, danh sách, bảy hàng đầu, nhãn (11 nút, đều giữ đời). Lần hai: chỉ danh sách (giữ đời)
    // và mười hàng mới; bảy hàng đầu bị gỡ.
    assert_eq!(s.nodes_reconciled, 11 + 11);
    assert_eq!(
        (s.nodes_classified, s.node_allocs, s.nodes_removed),
        (11 + 1, 10, 7)
    );
}

/// Oracle của bit trên danh sách ảo: cuộn bằng con lăn (trong và ngoài dải đã có), phím, kéo con trượt, đổi số hàng, đổi cỡ
/// cửa sổ; sau mỗi nhóm sự kiện một khung chỉ vẽ phải có bit rỗng.
#[test]
fn the_invalidation_oracle_holds_on_virtual_list_scenarios() {
    let mut twice = 0;
    let mut scrolled = 0;
    for seed in 0..24u64 {
        let mut rng = Rng(31_000 + seed);
        let (mut app, mut host) = virtual_app(400);
        let mut f0 = capture(&app, &mut host, "mở đầu");
        for event in key_events(NamedKey::Tab) {
            app.handle(event, &mut host);
        }
        for step in 0..40 {
            let mut label = "con lăn";
            match rng.below(8) {
                0 | 1 => {
                    let rows = [1.0, -1.0, -3.0, 12.0, -40.0, 0.5][rng.below(6)];
                    app.handle(virtual_wheel(rows * 28.0), &mut host);
                }
                2 | 3 => {
                    label = "phím";
                    let key = [
                        NamedKey::ArrowDown,
                        NamedKey::ArrowDown,
                        NamedKey::ArrowUp,
                        NamedKey::Home,
                        NamedKey::End,
                    ][rng.below(5)];
                    for _ in 0..1 + rng.below(6) {
                        for event in key_events(key) {
                            app.handle(event, &mut host);
                        }
                    }
                }
                4 | 5 => {
                    label = "kéo con trượt";
                    let node = app.layout().get(&virtual_view()).expect("vùng cuộn");
                    if let Some(thumb) = node.scroll.and_then(|s| s.thumb) {
                        let from = Point::new(
                            thumb.origin.x + thumb.size.width / 2.0,
                            thumb.origin.y + thumb.size.height / 2.0,
                        );
                        let to = Point::new(from.x, rng.below(112) as f32);
                        let button = |state, position| PlatformEvent::PointerButton {
                            button: PointerButton::Primary,
                            state,
                            position,
                        };
                        app.handle(PlatformEvent::PointerMoved { position: from }, &mut host);
                        app.handle(button(ButtonState::Pressed, from), &mut host);
                        app.handle(PlatformEvent::PointerMoved { position: to }, &mut host);
                        app.handle(button(ButtonState::Released, to), &mut host);
                    }
                }
                6 => {
                    label = "số hàng";
                    let total = [0, 3, 200, 400, 401][rng.below(5)];
                    app.post(app.last_scope(), [VirtualMsg::Total(total)], &mut host);
                }
                _ => {
                    label = "cửa sổ";
                    let size = [
                        Size::new(320.0, 240.0),
                        Size::new(320.0, 60.0),
                        Size::new(150.0, 400.0),
                    ][rng.below(3)];
                    app.handle(resized(size, 1.0), &mut host);
                }
            }
            app.handle(redraw(), &mut host);
            let ctx = format!("seed {seed} bước {step} ({label})");
            let f1 = capture(&app, &mut host, &ctx);
            check(&f0, &f1, &ctx, false);
            twice += usize::from(f1.stats.applies == 2);
            scrolled += usize::from(f1.stats.applies == 1 && f1.stats.rebuilds == 0);
            app.handle(redraw(), &mut host);
            let f2 = capture(&app, &mut host, &ctx);
            check(&f1, &f2, &format!("{ctx}, khung kế"), true);
            f0 = f2;
        }
    }
    assert!(twice > 20, "khung áp hai lần: {twice}");
    assert!(scrolled > 20, "khung chỉ cuộn có áp: {scrolled}");
}

/// Bảng ba cột trên một nhãn.
struct TableApp {
    /// Trong một `scroll_row`, hẹp hơn các cột.
    sideways: bool,
    /// Cột thứ ba chứa một nút, bật tắt được theo hàng đang chọn.
    widgets: bool,
    cols: Vec<f32>,
    selected: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
enum TableMsg {
    Cols(Vec<f32>),
    Select(usize),
}

impl Ui for TableApp {
    type Msg = TableMsg;

    fn update(&mut self, msg: TableMsg) {
        match msg {
            TableMsg::Cols(cols) => self.cols = cols,
            TableMsg::Select(row) => self.selected = Some(row),
        }
    }

    fn view(&self) -> Element<TableMsg> {
        let (selected, widgets) = (self.selected, self.widgets);
        let rows = VirtualList::new(
            200,
            RowHeight::Fixed(28.0),
            |i| Key::new(format!("h{i}")),
            move |i| {
                let cells = ["tên dài của hàng", "cỡ của hàng", "ngày sửa"];
                let mut row = TableRow::new(format!("h{i}"), cells, TableMsg::Select(i));
                if widgets && i % 3 != 1 {
                    // Hàng đang chọn có nút ở cột khác: cột của widget đổi khi chọn.
                    let column = if selected == Some(i) { 1 } else { 2 };
                    row = row.widget(column, Element::button("Mở", TableMsg::Select(i + 1)));
                }
                VirtualRow::Cells(row.selected(selected == Some(i)))
            },
        );
        let columns = vec![
            TableColumn::fill("Tên", self.cols[0]),
            TableColumn::fixed("Cỡ", self.cols[1]).align_end(),
            TableColumn::fixed("Sửa", self.cols[2]),
        ];
        let table = Table::new(columns, rows.first_selected(selected), TableMsg::Cols);
        let table = Element::table(table);
        let table = if self.sideways {
            Element::scroll_row(vec![table]).fill()
        } else {
            table
        };
        Element::column(vec![table, Element::label("chân")])
    }
}

/// Oracle của bit trên bảng: rê vạch tiêu đề, nhả, cuộn, nhấp hàng, phím. Rê vạch không đổi `rect` của hàng nào, chỉ đổi
/// mép các cột (`LayoutNode::columns`). Nửa số seed đặt bảng trong một `scroll_row` hẹp và cuộn cả hai trục.
#[test]
fn the_invalidation_oracle_holds_on_a_table() {
    let button = |state, position| PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    };
    let mut dragged = 0;
    let mut slid = 0;
    for seed in 0..24u64 {
        let sideways = seed >= 12;
        let mut rng = Rng(47_000 + seed);
        let mut host = FakeHost::new();
        let mut app = UiApp::new(TableApp {
            sideways,
            widgets: seed % 2 == 1,
            cols: vec![1.0, 80.0, 90.0],
            selected: None,
        });
        let width = if sideways { 150.0 } else { 360.0 };
        app.handle(resized(Size::new(width, 240.0), 1.0), &mut host);
        app.handle(redraw(), &mut host);
        app.handle(redraw(), &mut host);
        let mut f0 = capture(&app, &mut host, "mở đầu");
        let mut held: Option<Point> = None;
        for step in 0..40 {
            let label = match rng.below(6) {
                0..=2 => {
                    let from = held.unwrap_or_else(|| {
                        let nodes = app.layout().nodes().iter();
                        let bars: Vec<_> = nodes.filter(|n| n.tag == "splitter").collect();
                        let bar = bars[rng.below(bars.len())].rect;
                        Point::new(bar.origin.x + 4.0, bar.origin.y + 8.0)
                    });
                    if held.is_none() {
                        app.handle(PlatformEvent::PointerMoved { position: from }, &mut host);
                        app.handle(button(ButtonState::Pressed, from), &mut host);
                    }
                    let to = Point::new(from.x + rng.below(61) as f32 - 30.0, from.y);
                    app.handle(PlatformEvent::PointerMoved { position: to }, &mut host);
                    held = Some(to);
                    "rê vạch"
                }
                3 => {
                    let at = held.take().unwrap_or(Point::new(40.0, 60.0));
                    app.handle(button(ButtonState::Pressed, at), &mut host);
                    app.handle(button(ButtonState::Released, at), &mut host);
                    "nhả hay nhấp"
                }
                4 => {
                    let y = [28.0, -56.0, -7.0][rng.below(3)];
                    if sideways {
                        let x = [-40.0, -9.0, 25.0][rng.below(3)];
                        let wheel = PlatformEvent::Scroll {
                            delta: ScrollDelta::Points { x, y },
                            position: Point::new(40.0, 60.0),
                        };
                        app.handle(wheel, &mut host);
                    } else {
                        app.handle(virtual_wheel(y), &mut host);
                    }
                    "con lăn"
                }
                _ => {
                    for event in key_events([NamedKey::Tab, NamedKey::ArrowDown][rng.below(2)]) {
                        app.handle(event, &mut host);
                    }
                    "phím"
                }
            };
            app.handle(redraw(), &mut host);
            let ctx = format!("seed {seed} bước {step} ({label})");
            let f1 = capture(&app, &mut host, &ctx);
            check(&f0, &f1, &ctx, false);
            dragged += usize::from(held.is_some() && f1.stats.rebuilds == 0);
            let row = app.layout().nodes().iter().find(|n| n.tag == "scroll_row");
            let offset = row.and_then(|n| n.scroll).map_or(0.0, |s| s.offset);
            slid += usize::from(offset > 0.0);
            app.handle(redraw(), &mut host);
            let f2 = capture(&app, &mut host, &ctx);
            check(&f1, &f2, &format!("{ctx}, khung kế"), true);
            f0 = f2;
        }
    }
    assert!(dragged > 50, "khung chỉ kéo: {dragged}");
    assert!(slid > 50, "khung đã cuộn ngang: {slid}");
}

/// Nhãn `wrap` trong ô đầu của một `split_pane`.
struct WrapSplit;

impl Ui for WrapSplit {
    type Msg = ();

    fn update(&mut self, _msg: ()) {}

    fn view(&self) -> Element<()> {
        let text = Element::label("một nhãn dài phải xuống dòng trong ô hẹp").wrap(true);
        let panes = vec![
            Pane::fixed(text, 100.1),
            Pane::fill(Element::stack(vec![]), 1.0),
        ];
        Element::split_pane(SplitPane::row(panes, |_| ()))
    }
}

/// ui#74: kéo vạch chưa tới một pixel: mọi hộp đã snap giữ nguyên, chỉ bề rộng xuống dòng (`LayoutNode::wrap_width`) và lệnh
/// vẽ chữ của nhãn đổi. Quy tắc 3 phải tính cả bề rộng đó.
#[test]
fn a_wrap_width_change_without_a_moved_box_is_a_geometry_change() {
    let mut host = FakeHost::new();
    let mut app = UiApp::new(WrapSplit);
    app.handle(resized(Size::new(308.0, 200.0), 1.0), &mut host);
    app.handle(redraw(), &mut host);
    let bar = app.layout().nodes().iter().find(|n| n.tag == "splitter");
    let bar = bar.expect("có vạch").rect.origin;
    let from = Point::new(bar.x + 4.0, bar.y + 8.0);
    app.handle(PlatformEvent::PointerMoved { position: from }, &mut host);
    let press = PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state: ButtonState::Pressed,
        position: from,
    };
    app.handle(press, &mut host);
    app.handle(redraw(), &mut host);
    let f0 = capture(&app, &mut host, "đã nhấn");
    let label = |app: &UiApp<WrapSplit>| {
        let node = app.layout().nodes().iter().find(|n| n.tag == "label");
        node.expect("có nhãn").clone()
    };
    let before = label(&app);
    let to = Point::new(from.x + 0.25, from.y);
    app.handle(PlatformEvent::PointerMoved { position: to }, &mut host);
    app.handle(redraw(), &mut host);
    let f1 = capture(&app, &mut host, "đã rê");
    let after = label(&app);
    assert_eq!((before.rect, before.content), (after.rect, after.content));
    assert_ne!(before.wrap_width, after.wrap_width, "tiền đề");
    check(&f0, &f1, "đã rê", false);
}
