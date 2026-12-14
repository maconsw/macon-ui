//! Mô hình tham chiếu **độc lập** cho chữ của `ListView` (U-LIST-MEASURE, Codex list-measure-r2): dựng hàng qua `UiApp`
//! (`Harness`), rồi chỉ đọc **display list đã vẽ**. Với mỗi `TextPrimitive` và clip của nó, mô hình đo lại **chính chuỗi
//! và span của primitive** bằng host (không dùng bảng mà danh sách đã dùng để cắt) và đòi:
//!
//! - gốc chữ không trước mép trái clip; với vùng chữ của hàng (clip cao bằng hàng), gốc **trùng** mép trái clip;
//! - mép phải của chữ (gốc + bề rộng đo lại) không quá mép phải clip;
//! - các vùng clip đã vẽ (ô icon, vùng chữ) không giao nhau theo pixel đã snap.
//!
//! Và (Codex list-measure-r3, r4 #2) **không bỏ chữ khi tiền tố vừa**: với chữ chính, chữ huy hiệu và tiêu đề nhóm (vùng
//! của chúng là đúng chỗ dành cho chữ) của **mọi** hàng, kể cả hàng không phát chữ đó (vùng tính theo mô hình mép, đối
//! chiếu với clip khi có chữ), mọi tiền tố dài hơn phần đã vẽ (chuỗi dài: lấy mẫu có hạt cố định), đo liền chuỗi, không vừa
//! vùng. Host có bề rộng tiền tố không đơn điệu chỉ được bảo đảm cực đại cục bộ: tiền tố dài hơn một grapheme không vừa.
//!
//! Bốn host: `Kerning`, host giả có kerning theo cặp ký tự (cả `CaretMetrics` lẫn `measure_text`), nên vị trí con trỏ
//! trong cả chuỗi khác bề rộng của tiền tố đứng riêng (`AV`: bảng `[0, 6, 14]`, `A` đứng riêng rộng 8: phản ví dụ của
//! Codex list-measure-r2 #1; `fi`: bảng `[0, 7.5, 14.5]`, `f` đứng riêng rộng 7: r3 #1); `Spacey`, host giả chỉ có
//! `measure_text` mà một cặp `" A"` rộng hơn tổng hai ký tự (bảng theo đoạn của `UiApp` cắt ở khoảng trắng rồi cộng: r3
//! #2; sai lệch tích luỹ theo độ dài chuỗi: r4 #1); `Wobbly`, host giả có bề rộng tiền tố không đơn điệu (r4 #2); và phông
//! thật đi kèm repo (Be Vietnam Pro), đo lại bằng `TextSystem::layout_text` với span của primitive (bố cục mà engine vẽ).

use macon_ui::components::{Element, TextRole};
use macon_ui::engine::display_list::{ClipShape, DisplayList, Primitive, TextPrimitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::text::{Span, TextStyle, TextSystem};
use macon_ui::icons::Icon;
use macon_ui::layouts::{Length, TextMeasure};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::themes::{ColorRole, Theme};
use macon_ui::widgets::list::{ListItem, ListSection, ListView};
use macon_ui::widgets::tabs::StatusBadge;
use macon_ui::widgets::text_input::CaretMetrics;

/// Chiều cao một hàng của theme (`controls.list_row_height`).
const ROW: f32 = 28.0;
/// Các scale được kiểm.
const SCALES: [f32; 5] = [1.0, 1.25, 1.5, 2.0, 3.0];

// ---------------------------------------------------------------------------------------------
// Host giả có kerning
// ---------------------------------------------------------------------------------------------

/// Host giả có kerning theo cặp ký tự kề nhau. Bút sau một ký tự cộng advance của nó và kerning với ký tự **sau** nó, nên
/// vị trí con trỏ ở giữa một cặp có kerning (trong cả chuỗi) khác bề rộng của tiền tố đứng riêng (không có ký tự sau).
#[derive(Debug, Clone, Copy, Default)]
struct Kerning;

/// Advance của `c` ở cỡ `size`: `A`, `V` rộng 8 dp và `W` rộng 10 dp ở mọi cỡ; ký tự khác 0,5 em.
fn advance(c: char, size: f32) -> f32 {
    match c {
        'A' | 'V' => 8.0,
        'W' => 10.0,
        _ => size * 0.5,
    }
}

/// Kerning của cặp `a`, `b` (dp; âm: kéo lại gần).
fn kern(a: char, b: char) -> f32 {
    match (a, b) {
        ('A', 'V') | ('V', 'A') => -2.0,
        ('W', 'A') | ('A', 'W') => -1.5,
        ('T', 'o') => -1.25,
        ('f', 'i') => 0.5,
        _ => 0.0,
    }
}

/// Bút trước từng ký tự của `text` dàn **một mình**, và bút sau ký tự cuối: (byte, hoành độ).
fn pens(text: &str, size: f32) -> Vec<(usize, f32)> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut out = Vec::with_capacity(chars.len() + 1);
    let mut x = 0.0_f32;
    for (i, &(byte, c)) in chars.iter().enumerate() {
        out.push((byte, x));
        x += advance(c, size) + chars.get(i + 1).map_or(0.0, |&(_, next)| kern(c, next));
    }
    out.push((text.len(), x));
    out
}

/// Mô hình tham chiếu: bề rộng của `text` dàn một mình ở cỡ `size`.
fn alone(text: &str, size: f32) -> f32 {
    pens(text, size).last().map_or(0.0, |p| p.1)
}

impl CaretMetrics for Kerning {
    fn caret_positions(&mut self, text: &str, style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        let pens = pens(text, style.size);
        stops
            .iter()
            .map(|&s| pens.iter().find(|p| p.0 == s).map_or(0.0, |p| p.1))
            .collect()
    }
}

/// `measure_text` của host `Kerning`: chính chuỗi dàn một mình (cùng mô hình với `CaretMetrics` của nó).
impl TextMeasure for Kerning {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        Size::new(alone(text, style.size), style.size * 1.25)
    }
}

#[test]
fn the_kerning_host_differs_between_the_whole_string_and_a_prefix() {
    let style = TextStyle::new(12.0);
    assert_eq!(
        Kerning.caret_positions("AV", &style, &[0, 1, 2]),
        vec![0.0, 6.0, 14.0]
    );
    assert_eq!(
        alone("A", 12.0),
        8.0,
        "`A` đứng riêng rộng hơn vị trí con trỏ 6 của nó trong `AV`"
    );
    let body = TextStyle::new(14.0);
    assert_eq!(
        Kerning.caret_positions("fi", &body, &[0, 1, 2]),
        vec![0.0, 7.5, 14.5]
    );
    assert_eq!(
        Kerning.measure("f", &body).width,
        7.0,
        "`f` đứng riêng hẹp hơn vị trí con trỏ 7,5 của nó trong `fi`"
    );
}

// ---------------------------------------------------------------------------------------------
// Host giả có tương tác qua khoảng trắng
// ---------------------------------------------------------------------------------------------

/// Host giả chỉ có `measure_text`: mọi ký tự rộng 6 dp (mọi cỡ), riêng mỗi cặp `" A"` liền nhau rộng thêm 2 dp (14 dp
/// cho cặp). Bản đo theo đoạn của `UiApp` (không có `CaretMetrics`) cắt đoạn sau khoảng trắng và đo `" "` bằng
/// `measure(" x") - measure("x") = 6`, rồi cộng `"A"` rộng 6: bảng cho `" A"` rộng 12, còn primitive dàn liền rộng 14.
#[derive(Debug, Clone, Copy, Default)]
struct Spacey;

/// Bề rộng của `text` dàn liền theo `Spacey`.
fn spacey(text: &str) -> f32 {
    6.0 * text.chars().count() as f32 + 2.0 * text.matches(" A").count() as f32
}

impl TextMeasure for Spacey {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        Size::new(spacey(text), style.size * 1.25)
    }
}

// ---------------------------------------------------------------------------------------------
// Host giả có bề rộng tiền tố không đơn điệu
// ---------------------------------------------------------------------------------------------

/// Host giả có bề rộng tiền tố **không đơn điệu** (Codex list-measure-r4 #2): `A` rộng 2 dp, `B` 4 dp, `C` 10 dp, ký tự
/// khác 0,5 em; chuỗi **kết thúc** bằng `A` thêm 6 dp (nét đuôi chỉ vẽ ở cuối dòng). Nên `A`, `AB`, `ABC` rộng 8, 6, 16:
/// thêm một grapheme có thể làm chuỗi hẹp đi. Vị trí con trỏ (`CaretMetrics`) là bề rộng của từng tiền tố đo riêng,
/// lấy cực đại dồn (bảng không giảm): `ABC` cho `[0, 8, 8, 16]`.
#[derive(Debug, Clone, Copy, Default)]
struct Wobbly;

/// Bề rộng của `text` dàn liền ở cỡ `size` theo `Wobbly`.
fn wobbly(text: &str, size: f32) -> f32 {
    let advance: f32 = text
        .chars()
        .map(|c| match c {
            'A' => 2.0,
            'B' => 4.0,
            'C' => 10.0,
            _ => size * 0.5,
        })
        .sum();
    advance + if text.ends_with('A') { 6.0 } else { 0.0 }
}

impl CaretMetrics for Wobbly {
    fn caret_positions(&mut self, text: &str, style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        let mut most = 0.0_f32;
        stops
            .iter()
            .map(|&s| {
                most = most.max(wobbly(&text[..s], style.size));
                most
            })
            .collect()
    }
}

impl TextMeasure for Wobbly {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        Size::new(wobbly(text, style.size), style.size * 1.25)
    }
}

#[test]
fn the_wobbly_host_narrows_when_a_grapheme_follows_a_final_a() {
    let style = TextStyle::new(14.0);
    let widths: Vec<f32> = ["A", "AB", "ABC"]
        .iter()
        .map(|t| Wobbly.measure(t, &style).width)
        .collect();
    assert_eq!(widths, vec![8.0, 6.0, 16.0]);
    assert_eq!(
        Wobbly.caret_positions("ABC", &style, &[0, 1, 2, 3]),
        vec![0.0, 8.0, 8.0, 16.0]
    );
}

#[test]
fn the_spacey_host_widens_a_space_before_a() {
    let style = TextStyle::new(12.0);
    assert_eq!(Spacey.measure(" A", &style).width, 14.0);
    assert_eq!(
        Spacey.measure(" x", &style).width - Spacey.measure("x", &style).width
            + Spacey.measure("A", &style).width,
        12.0,
        "đo theo đoạn rồi cộng: hẹp hơn chuỗi liền"
    );
}

// ---------------------------------------------------------------------------------------------
// App và display list
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Pick,
}

/// Một danh sách: lề trái (dp), bề rộng (dp), các nhóm.
#[derive(Debug, Clone)]
struct Case {
    lead: f32,
    width: f32,
    sections: Vec<ListSection<Msg>>,
}

impl Case {
    fn rows(&self) -> usize {
        self.sections
            .iter()
            .map(|s| usize::from(s.title.is_some()) + s.items.len())
            .sum()
    }
}

/// Các danh sách xếp dọc, mỗi danh sách trong một hàng có lề trái riêng.
struct Lists {
    theme: Theme,
    cases: Vec<Case>,
}

impl Ui for Lists {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn view(&self) -> Element<Msg> {
        Element::column(
            self.cases
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    Element::row(vec![
                        Element::column(Vec::new()).width(Length::Fixed(c.lead)),
                        Element::list(ListView::new(c.sections.clone()))
                            .with_key(format!("l{i}"))
                            .width(Length::Fixed(c.width)),
                    ])
                })
                .collect(),
        )
    }

    fn theme(&self) -> Theme {
        self.theme
    }
}

/// Host của một lần dựng khung.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Host {
    /// `CaretMetrics` và `measure_text` theo `Kerning`.
    Kerning,
    /// Chỉ `measure_text`, theo `Spacey` (bảng con trỏ do `UiApp` dựng theo đoạn).
    Spacey,
    /// `CaretMetrics` và `measure_text` theo `Wobbly` (bề rộng tiền tố không đơn điệu).
    Wobbly,
    /// Chỉ `measure_text`, phông thật.
    RealFont,
}

impl Host {
    /// Bề rộng tiền tố của host này có đơn điệu không (thêm grapheme không làm hẹp đi): chỉ khi đó tiền tố được giữ là
    /// tiền tố **dài nhất** vừa; host không đơn điệu chỉ được bảo đảm cực đại cục bộ (`check_maximal`).
    fn monotone(self) -> bool {
        self != Self::Wobbly
    }

    /// Bề rộng của primitive `t` đã vẽ, đo lại theo host này trên **chính chuỗi và span của nó**.
    fn width(self, font: &mut TextSystem, t: &TextPrimitive) -> f32 {
        match self {
            Self::Kerning => kerned_width(t),
            Self::Spacey => runs(t).into_iter().map(|(run, _)| spacey(run)).sum(),
            Self::Wobbly => runs(t)
                .into_iter()
                .map(|(run, size)| wobbly(run, size))
                .sum(),
            Self::RealFont => {
                font.layout_text(&t.text, &t.style, &t.spans)
                    .expect("dàn được chữ đã vẽ")
                    .size()
                    .width
            }
        }
    }
}

/// Khung đã vẽ của `cases` với `theme` ở `scale`, trên `host`.
fn render(theme: Theme, scale: f32, cases: Vec<Case>, host: Host) -> DisplayList {
    render_rows(theme, scale, cases, host).0
}

/// Tag layout của một hàng danh sách (`ListEntry`, cả tiêu đề nhóm).
const ENTRY_TAG: &str = "list_entry";

/// Như [`render`], kèm `rect` của mọi hàng danh sách theo thứ tự cây (layout đã snap gốc và cỡ của hàng theo pixel).
fn render_rows(theme: Theme, scale: f32, cases: Vec<Case>, host: Host) -> (DisplayList, Vec<Rect>) {
    let width = cases.iter().map(|c| c.lead + c.width).fold(0.0, f32::max) + 16.0;
    let height = cases.iter().map(|c| c.rows() as f32 * ROW).sum::<f32>() + 16.0;
    let app = Lists { theme, cases };
    let builder = Harness::builder(app, Size::new(width, height)).scale(scale);
    let mut h = match host {
        Host::Kerning => builder.caret_metrics(Kerning).measure(Kerning).start(),
        Host::Spacey => builder.measure(Spacey).start(),
        Host::Wobbly => builder.caret_metrics(Wobbly).measure(Wobbly).start(),
        Host::RealFont => builder.measure(real_font()).start(),
    };
    let list = h.render().clone();
    let rows = h
        .layout()
        .nodes()
        .iter()
        .filter(|n| n.tag == ENTRY_TAG)
        .map(|n| n.rect)
        .collect();
    (list, rows)
}

fn intersect(a: Rect, b: Rect) -> Rect {
    let left = a.origin.x.max(b.origin.x);
    let top = a.origin.y.max(b.origin.y);
    let right = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let bottom = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    Rect::new(
        Point::new(left, top),
        Size::new((right - left).max(0.0), (bottom - top).max(0.0)),
    )
}

/// Các nhóm clip đã vẽ (clip lồng nhau thì giao), mỗi nhóm với các chữ nằm trực tiếp trong nó; chữ ngoài mọi clip
/// thì vào nhóm `None`.
fn groups(list: &DisplayList) -> Vec<(Option<Rect>, Vec<TextPrimitive>)> {
    fn texts(list: &DisplayList) -> Vec<TextPrimitive> {
        list.iter()
            .filter_map(|p| match p {
                Primitive::Text(t) => Some(t.clone()),
                _ => None,
            })
            .collect()
    }
    fn walk(list: &DisplayList, clip: Rect, out: &mut Vec<(Option<Rect>, Vec<TextPrimitive>)>) {
        for p in list.iter() {
            if let Primitive::Clip(group) = p {
                let ClipShape::Rect(shape) = *group.shape() else {
                    panic!("hình clip lạ");
                };
                let inner = intersect(clip, shape);
                out.push((Some(inner), texts(group.content())));
                walk(group.content(), inner, out);
            }
        }
    }
    let mut out = vec![(None, texts(list))];
    let everything = Rect::new(Point::new(-1e9, -1e9), Size::new(2e9, 2e9));
    walk(list, everything, &mut out);
    out
}

/// Các đoạn một cỡ chữ của `t` (chia theo span): (chuỗi, cỡ).
fn runs(t: &TextPrimitive) -> Vec<(&str, f32)> {
    let mut cuts = vec![0, t.text.len()];
    for s in &t.spans {
        cuts.extend([s.range.start, s.range.end]);
    }
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .map(|w| {
            let size = t
                .spans
                .iter()
                .find(|s| s.range.start <= w[0] && w[1] <= s.range.end)
                .and_then(|s| s.size)
                .unwrap_or(t.style.size);
            (&t.text[w[0]..w[1]], size)
        })
        .collect()
}

/// Bề rộng của primitive `t` theo host `Kerning`: mỗi đoạn một cỡ chữ dàn riêng (host giả không có kerning qua chỗ đổi
/// cỡ), rồi cộng.
fn kerned_width(t: &TextPrimitive) -> f32 {
    runs(t)
        .into_iter()
        .map(|(run, size)| alone(run, size))
        .sum()
}

/// Bộ kiểm một khung đã vẽ.
struct Check<'a> {
    what: &'a str,
    scale: f32,
    /// Sai số cho mép phải (dp).
    tolerance: f32,
    /// Kiểm cả glyph của ô icon (clip không cao bằng hàng). Ô icon có cỡ cố định ở đầu hàng và bị cắt theo hàng khi hàng
    /// hẹp hơn nó (từ U-LIST), nên chỉ kiểm ở hàng đủ rộng; vùng clip của nó vẫn được kiểm không giao vùng nào.
    icons: bool,
}

impl Check<'_> {
    /// Kiểm `list` theo mô hình tham chiếu; `width` đo lại một primitive (chính chuỗi và span của nó). Trả các chữ đã
    /// kiểm.
    fn run(&self, list: &DisplayList, mut width: impl FnMut(&TextPrimitive) -> f32) -> Vec<String> {
        let what = self.what;
        let groups = groups(list);
        let mut checked = Vec::new();
        for (clip, texts) in &groups {
            let Some(clip) = clip else {
                assert!(texts.is_empty(), "{what}: chữ không có clip: {texts:?}");
                continue;
            };
            let row_zone = (clip.size.height - ROW).abs() < 1e-3;
            if !(row_zone || self.icons) {
                continue;
            }
            let (left, right) = (clip.origin.x, clip.origin.x + clip.size.width);
            for t in texts {
                if row_zone {
                    assert!(
                        (t.origin.x - left).abs() < 1e-4,
                        "{what}: gốc chữ {:?} ở {} khác mép trái clip {left} ({clip:?})",
                        t.text,
                        t.origin.x
                    );
                } else {
                    assert!(
                        t.origin.x >= left - 1e-4,
                        "{what}: gốc chữ {:?} ở {} trước mép trái clip {left} ({clip:?})",
                        t.text,
                        t.origin.x
                    );
                }
                let end = t.origin.x + width(t);
                assert!(
                    end <= right + self.tolerance,
                    "{what}: chữ {:?} (span {:?}) tới {end}, quá mép phải clip {right} ({clip:?})",
                    t.text,
                    t.spans
                );
                checked.push(t.text.clone());
            }
        }
        // Các vùng clip có diện tích theo pixel đã snap không chung pixel nào.
        let px = |v: f32| (v * self.scale).round() as i64;
        let boxes: Vec<_> = groups
            .iter()
            .filter_map(|(clip, _)| *clip)
            .map(|r| {
                let (x0, x1) = (px(r.origin.x), px(r.origin.x + r.size.width));
                let (y0, y1) = (px(r.origin.y), px(r.origin.y + r.size.height));
                (x0, x1, y0, y1, r)
            })
            .filter(|b| b.1 > b.0 && b.3 > b.2)
            .collect();
        for (i, a) in boxes.iter().enumerate() {
            for b in &boxes[i + 1..] {
                assert!(
                    !(a.0 < b.1 && b.0 < a.1 && a.2 < b.3 && b.2 < a.3),
                    "{what}: clip {:?} giao clip {:?} theo pixel (scale {})",
                    a.4,
                    b.4,
                    self.scale
                );
            }
        }
        checked
    }
}

fn badge(text: Option<&str>) -> StatusBadge {
    let badge = StatusBadge::new(Icon::StatusWorking, ColorRole::Success, "đang chạy");
    match text {
        Some(text) => badge.text(text),
        None => badge,
    }
}

/// Mục `key`: chữ chính, chữ phụ, chữ cuối hàng, huy hiệu (`None`: không có; `Some(None)`: chỉ icon).
fn item(
    key: &str,
    primary: &str,
    secondary: Option<&str>,
    trailing: Option<&str>,
    leading: Option<Option<&str>>,
) -> ListItem<Msg> {
    let mut item = ListItem::new(key.to_owned(), primary, Msg::Pick);
    if let Some(s) = secondary {
        item = item.secondary(s);
    }
    if let Some(t) = trailing {
        item = item.trailing(t);
    }
    if let Some(text) = leading {
        item = item.leading(badge(text));
    }
    item
}

fn flat(lead: f32, width: f32, items: Vec<ListItem<Msg>>) -> Case {
    Case {
        lead,
        width,
        sections: vec![ListSection::new("s", items)],
    }
}

/// Phông thật đi kèm repo (Be Vietnam Pro, của `examples/gallery_render`).
fn real_font() -> TextSystem {
    TextSystem::with_font_data(
        include_bytes!("../examples/gallery_render/fonts/BeVietnamPro-Regular.ttf").to_vec(),
    )
    .expect("nạp được Be Vietnam Pro")
}

// ---------------------------------------------------------------------------------------------
// Ca xác định
// ---------------------------------------------------------------------------------------------

/// Codex list-measure-r2 #1, theo đúng phản ví dụ: bảng của `AV` cho `A` ở 6 dp nhưng `A` vẽ riêng rộng 8 dp. Chữ chính
/// `AV` trong vùng 7 dp (hàng 23 dp, pad 8) không được vẽ `A`; chữ phụ `AV` sau `x` + khoảng hở (21 dp, còn 7 dp) không
/// được vẽ `x  A` (29 dp trong 28 dp) mà lùi về `x`. Thân 14 dp (`x`, dấu cách: 7 dp), chú thích 12 dp.
#[test]
fn a_kerned_prefix_wider_than_its_caret_position_is_cut_further() {
    let cases = vec![
        flat(0.0, 23.0, vec![item("a", "AV", None, None, None)]),
        flat(0.0, 44.0, vec![item("b", "x", Some("AV"), None, None)]),
    ];
    let list = render(Theme::light(), 1.0, cases, Host::Kerning);
    let check = Check {
        what: "AV",
        scale: 1.0,
        tolerance: 1e-3,
        icons: true,
    };
    let drawn = check.run(&list, kerned_width);
    assert_eq!(drawn, vec!["x".to_owned()], "chỉ còn `x` được vẽ");
}

/// Như trên với chữ cuối hàng: pad 2, hàng 18 dp, chữ cuối hàng `AV` có tối đa 0,4 × 18 = 7,2 dp; bảng cho `A` ở 6 dp
/// nhưng `A` vẽ riêng rộng 8 dp, nên không vẽ gì.
#[test]
fn a_kerned_trailing_prefix_wider_than_its_share_is_not_drawn() {
    let mut theme = Theme::light();
    theme.spacing.sm = 2.0;
    let cases = vec![flat(0.0, 18.0, vec![item("a", "", None, Some("AV"), None)])];
    let list = render(theme, 1.0, cases, Host::Kerning);
    let check = Check {
        what: "AV cuối hàng",
        scale: 1.0,
        tolerance: 1e-3,
        icons: true,
    };
    assert!(
        check.run(&list, kerned_width).is_empty(),
        "không chữ nào vừa"
    );
}

/// Codex list-measure-r3 #1, theo đúng phản ví dụ: bảng của `fi` (thân 14 dp) là `[0, 7.5, 14.5]` nên không vị trí nào
/// trong bảng vừa vùng 7 dp (hàng 23 dp, pad 8), nhưng `f` đứng riêng rộng đúng 7 dp: display list phải có `f` trong vùng
/// 7 dp. Cũng vậy với chữ cuối hàng (pad 2, hàng 15,5 dp: tối đa 0,4 × 15,5 = 6,2 dp; chú thích 12 dp: bảng
/// `[0, 6.5, 12.5]`, `f` riêng 6 dp).
#[test]
fn a_first_grapheme_that_fits_alone_is_drawn_even_when_the_table_says_no() {
    let list = render(
        Theme::light(),
        1.0,
        vec![flat(0.0, 23.0, vec![item("a", "fi", None, None, None)])],
        Host::Kerning,
    );
    let check = Check {
        what: "fi",
        scale: 1.0,
        tolerance: 1e-3,
        icons: true,
    };
    assert_eq!(check.run(&list, kerned_width), vec!["f".to_owned()]);
    let clip = groups(&list)
        .into_iter()
        .find(|(_, texts)| texts.iter().any(|t| t.text == "f"))
        .and_then(|(clip, _)| clip)
        .expect("`f` có clip");
    assert!((clip.size.width - 7.0).abs() < 1e-4, "vùng 7 dp: {clip:?}");

    let mut theme = Theme::light();
    theme.spacing.sm = 2.0;
    let list = render(
        theme,
        1.0,
        vec![flat(0.0, 15.5, vec![item("a", "", None, Some("fi"), None)])],
        Host::Kerning,
    );
    let check = Check {
        what: "fi cuối hàng",
        scale: 1.0,
        tolerance: 1e-3,
        icons: true,
    };
    assert_eq!(check.run(&list, kerned_width), vec!["f".to_owned()]);
}

/// Codex list-measure-r3 #2, theo đúng phản ví dụ: host chỉ có `measure_text` (`Spacey`: 6 dp/ký tự, `" A"` rộng 14 dp).
/// Bảng theo đoạn cho `" A"` rộng 12, nhưng primitive dàn liền rộng 14: hàng 40 dp, pad 8, scale 1 thì chữ cuối hàng
/// phải được cấp đủ 14 dp (clip `[18, 32]`, không phải `[20, 32]`). Chữ chính `" A"` trong vùng 13 dp (hàng 29 dp)
/// cũng không được giữ nguyên (14 > 13): chỉ còn dấu cách. Mọi chữ vừa clip của nó khi đo liền chuỗi.
#[test]
fn a_kept_text_is_measured_as_one_run_not_by_segments() {
    let cases = vec![
        flat(0.0, 40.0, vec![item("a", "", None, Some(" A"), None)]),
        flat(0.0, 29.0, vec![item("b", " A", None, None, None)]),
    ];
    let list = render(Theme::light(), 1.0, cases, Host::Spacey);
    let check = Check {
        what: "\" A\"",
        scale: 1.0,
        tolerance: 1e-3,
        icons: true,
    };
    let mut font = real_font();
    let drawn = check.run(&list, |t| Host::Spacey.width(&mut font, t));
    assert_eq!(drawn, vec![" A".to_owned(), " ".to_owned()]);
    let clip = groups(&list)
        .into_iter()
        .find(|(_, texts)| texts.iter().any(|t| t.text == " A"))
        .and_then(|(clip, _)| clip)
        .expect("`\" A\"` có clip");
    assert_eq!(
        (clip.origin.x, clip.origin.x + clip.size.width),
        (18.0, 32.0),
        "mép trái chữ cuối hàng đặt theo bề rộng liền chuỗi 14 dp"
    );
}

/// Codex list-measure-r4 #1 qua `UiApp`: host `Spacey`, chữ chính `" A"` × 100 (và × 1.000) trong vùng 420 dp (hàng 436 dp,
/// pad 8). Bảng theo đoạn (6 dp/ký tự) đề xuất byte 70, xa chỗ đúng hơn ngân sách lùi của pha cục bộ; display list phải
/// có đúng 30 cặp (byte 60, rộng đúng 420 dp), không bỏ trắng; mọi tiền tố dài hơn (lấy mẫu) không vừa.
#[test]
fn a_long_label_whose_table_drifts_far_keeps_the_longest_prefix() {
    for pairs in [100, 1000] {
        let cases = vec![flat(
            0.0,
            436.0,
            vec![item("a", &" A".repeat(pairs), None, None, None)],
        )];
        let theme = Theme::light();
        let (list, rects) = render_rows(theme, 1.0, cases.clone(), Host::Spacey);
        let what = format!("{pairs} cặp");
        let check = Check {
            what: &what,
            scale: 1.0,
            tolerance: 1e-3,
            icons: true,
        };
        let mut font = real_font();
        let drawn = check.run(&list, |t| Host::Spacey.width(&mut font, t));
        assert_eq!(drawn, vec![" A".repeat(30)], "{what}: giữ 30 cặp");
        let checked = check_maximal(&what, (&theme, 1.0), &cases, (&list, &rects), true, |t| {
            Host::Spacey.width(&mut font, t)
        });
        assert_eq!(checked, 1, "{what}: chữ chính được kiểm tối đại");
    }
}

/// Codex list-measure-r4 #2, host không đơn điệu (`Wobbly`: `A`, `AB`, `ABC` rộng 8, 6, 16 dp): chữ chính `ABC` trong vùng
/// 7 dp (hàng 23 dp, pad 8). `A` không vừa nhưng `AB` vừa: display list phải có `AB`, không bỏ trắng. Cũng vậy với tiêu
/// đề nhóm (`ABC` cỡ chú thích, vùng `[28, 35]` của hàng 43 dp: sau icon 16 dp và khoảng hở 4 dp).
#[test]
fn a_prefix_that_fits_after_a_wider_one_is_drawn() {
    let theme = Theme::light();
    let header = Case {
        lead: 0.0,
        width: 43.0,
        sections: vec![ListSection::new("g", Vec::new()).title("ABC")],
    };
    let cases = vec![
        flat(0.0, 23.0, vec![item("a", "ABC", None, None, None)]),
        header,
    ];
    let (list, rects) = render_rows(theme, 1.0, cases.clone(), Host::Wobbly);
    let check = Check {
        what: "ABC",
        scale: 1.0,
        tolerance: 1e-3,
        icons: false,
    };
    let mut font = real_font();
    let drawn = check.run(&list, |t| Host::Wobbly.width(&mut font, t));
    assert_eq!(drawn, vec!["AB".to_owned(), "AB".to_owned()]);
    let checked = check_maximal("ABC", (&theme, 1.0), &cases, (&list, &rects), false, |t| {
        Host::Wobbly.width(&mut font, t)
    });
    assert_eq!(checked, 2);
}

/// Codex list-measure-r2 #2: pad lẻ (8,25; 8,6; 0,1) ở năm scale. Vùng chữ (chữ chính khi không có huy hiệu, chữ sau
/// icon, chữ huy hiệu, chữ cuối hàng, tiêu đề nhóm) có gốc chữ **trùng** mép trái clip, và chữ vừa mép phải clip.
#[test]
fn odd_padding_starts_every_text_at_its_clip_left_edge() {
    for pad in [8.25, 8.6, 0.1] {
        let mut theme = Theme::light();
        theme.spacing.sm = pad;
        for scale in SCALES {
            let grouped = ListSection::new(
                "g",
                vec![
                    item("g1", "Mục", Some("phụ"), Some("(1)"), Some(None)),
                    item("g2", "Mục", None, None, None),
                ],
            )
            .title("Nhóm");
            let cases = vec![
                flat(
                    0.0,
                    160.0,
                    vec![item("a", "Mục không huy hiệu", None, Some("(1)"), None)],
                ),
                flat(
                    0.0,
                    160.0,
                    vec![item("b", "Mục", Some("phụ"), Some("(12)"), Some(None))],
                ),
                flat(
                    0.0,
                    160.0,
                    vec![item(
                        "c",
                        "Mục",
                        Some("phụ"),
                        Some("(3)"),
                        Some(Some("chờ")),
                    )],
                ),
                flat(
                    0.0,
                    60.0,
                    vec![item("d", "Mục rất dài", Some("phụ"), None, None)],
                ),
                Case {
                    lead: 0.0,
                    width: 160.0,
                    sections: vec![grouped],
                },
            ];
            let list = render(theme, scale, cases, Host::Kerning);
            let what = format!("pad {pad}, scale {scale}");
            let check = Check {
                what: &what,
                scale,
                tolerance: 1e-3,
                icons: true,
            };
            let drawn = check.run(&list, kerned_width);
            assert!(drawn.len() >= 10, "{what}: đủ chữ được vẽ: {drawn:?}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Số đo không hợp lệ của một đoạn chữ (Codex list-measure-r5 #1)
// ---------------------------------------------------------------------------------------------

/// Host giả 0,5 em mỗi ký tự; chuỗi có `§` (đoạn bị "đầu độc") đo ra `bad` (NaN, ±vô cực, âm).
#[derive(Debug, Clone, Copy)]
struct Poison(f32);

impl TextMeasure for Poison {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        let width = if text.contains('§') {
            self.0
        } else {
            text.chars().count() as f32 * style.size * 0.5
        };
        Size::new(width, style.size * 1.25)
    }
}

/// Chữ đã vẽ của `list`: (clip, primitive), mỗi cặp ở dạng `Debug` để so cả gốc, chuỗi, span và màu.
fn drawn_texts(list: &DisplayList) -> Vec<String> {
    groups(list)
        .into_iter()
        .flat_map(|(clip, texts)| texts.into_iter().map(move |t| format!("{clip:?} {t:?}")))
        .collect()
}

/// Khung đã vẽ của một danh sách một mục rộng `width` dp, host `Poison(bad)`.
fn render_poisoned(bad: f32, width: f32, item: ListItem<Msg>) -> DisplayList {
    let app = Lists {
        theme: Theme::light(),
        cases: vec![flat(0.0, width, vec![item])],
    };
    Harness::builder(app, Size::new(width + 16.0, 3.0 * ROW))
        .measure(Poison(bad))
        .start()
        .render()
        .clone()
}

/// Codex list-measure-r5 #1, bất biến của PM: số đo không hợp lệ (NaN, ±vô cực, âm) của **một** đoạn chữ chỉ làm đoạn
/// đó bị bỏ, không bao giờ dời hay bỏ đoạn khác. Phản ví dụ của Codex: hàng 140 dp, huy hiệu `"X"` đo NaN, chữ chính
/// `"a"` đo 7 dp: trước đây mép trái chữ chính thành vô cực và `"a"` bị bỏ. Với mỗi đoạn bị đầu độc (huy hiệu, chữ chính
/// và phụ, riêng chữ phụ, chữ cuối hàng) và mỗi số đo hỏng, display list phải **đúng bằng** khung của cùng mục bỏ hẳn
/// đoạn đó: các đoạn còn lại được vẽ đúng chuỗi, đúng gốc, đúng clip.
#[test]
fn a_bad_measurement_of_one_run_drops_only_that_run() {
    let cases: [(&str, ListItem<Msg>, ListItem<Msg>); 4] = [
        (
            "huy hiệu",
            item("a", "a", None, Some("(1)"), Some(Some("§X"))),
            item("a", "a", None, Some("(1)"), Some(None)),
        ),
        (
            "chữ chính + phụ",
            item("a", "§a", Some("§b"), Some("(1)"), Some(Some("X"))),
            item("a", "", None, Some("(1)"), Some(Some("X"))),
        ),
        (
            "chữ phụ",
            item("a", "abc", Some("§b"), Some("(1)"), Some(Some("X"))),
            item("a", "abc", None, Some("(1)"), Some(Some("X"))),
        ),
        (
            "chữ cuối hàng",
            item("a", "abc", Some("d"), Some("§1"), Some(Some("X"))),
            item("a", "abc", Some("d"), None, Some(Some("X"))),
        ),
    ];
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, -1e9] {
        for (name, poisoned, without) in &cases {
            for width in [140.0, 60.0] {
                let got = drawn_texts(&render_poisoned(bad, width, poisoned.clone()));
                let want = drawn_texts(&render_poisoned(bad, width, without.clone()));
                assert!(!want.is_empty(), "{name}, {bad}, {width} dp: còn đoạn khác");
                assert_eq!(
                    got, want,
                    "{name} đo {bad} (hàng {width} dp): các đoạn khác phải như khi không có nó"
                );
            }
        }
    }
}

/// Host giả 0,5 em mỗi ký tự; chỉ đúng chuỗi `text` đo ra `bad`.
#[derive(Debug, Clone, Copy)]
struct OnlyBad {
    text: &'static str,
    bad: f32,
}

impl TextMeasure for OnlyBad {
    fn measure(&mut self, text: &str, style: &TextStyle) -> Size {
        let width = if text == self.text {
            self.bad
        } else {
            text.chars().count() as f32 * style.size * 0.5
        };
        Size::new(width, style.size * 1.25)
    }
}

/// Codex list-measure-r6 #1, đúng phản ví dụ: hàng đủ rộng, host trả số đo hỏng **chỉ** cho đầu `"a  "` (chữ chính +
/// khoảng hở, đoạn `body` của primitive); chữ chính `"a"` đứng riêng và chữ phụ `"b"` đo được. Trước đây chữ phụ bị bỏ
/// và chữ chính `"a"` được vẽ. Bảng trạng thái: số đo của đoạn chữ chính là Bad, nên chữ chính bị bỏ cùng khoảng hở;
/// chữ phụ là đoạn một mình từ **mép trái vùng chữ chính**: đúng chuỗi `"b"`, đúng gốc và clip của vùng đó (như khung
/// không đầu độc, nơi `"a  b"` được vẽ), cỡ và màu chữ phụ (span phủ cả chuỗi); huy hiệu và chữ cuối hàng không đổi.
#[test]
fn a_bad_head_drops_only_the_primary_text_and_keeps_the_secondary() {
    let render_with = |measure: OnlyBad, width: f32| {
        let app = Lists {
            theme: Theme::light(),
            cases: vec![flat(
                0.0,
                width,
                vec![item("a", "a", Some("b"), Some("(1)"), Some(Some("X")))],
            )],
        };
        let list = Harness::builder(app, Size::new(width + 16.0, 3.0 * ROW))
            .measure(measure)
            .start()
            .render()
            .clone();
        groups(&list)
            .into_iter()
            .flat_map(|(clip, texts)| texts.into_iter().map(move |t| (clip, t)))
            .collect::<Vec<_>>()
    };
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, -1e-7] {
        let clean = render_with(OnlyBad { text: "", bad }, 140.0);
        let got = render_with(OnlyBad { text: "a  ", bad }, 140.0);
        let what = format!("đầu \"a  \" đo {bad}: {got:?} / không đầu độc {clean:?}");
        let (main_clip, main) = clean
            .iter()
            .find(|(_, t)| t.text == "a  b")
            .cloned()
            .expect("khung không đầu độc vẽ \"a  b\"");
        // Mọi chữ khác (huy hiệu, chữ cuối hàng) đúng như khung không đầu độc.
        let others = |v: &[(Option<Rect>, TextPrimitive)]| {
            v.iter()
                .filter(|(c, _)| *c != main_clip)
                .map(|p| format!("{p:?}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(others(&got), others(&clean), "{what}");
        assert_eq!(
            others(&clean).len(),
            3,
            "{what}: icon, huy hiệu và chữ cuối hàng"
        );
        let in_main: Vec<_> = got.iter().filter(|(c, _)| *c == main_clip).collect();
        assert_eq!(in_main.len(), 1, "{what}: một chữ trong vùng chữ chính");
        let t = &in_main[0].1;
        assert_eq!(t.text, "b", "{what}: chỉ còn chữ phụ");
        assert_eq!(
            t.origin, main.origin,
            "{what}: gốc là mép trái vùng chữ chính"
        );
        assert_eq!((t.style, t.color), (main.style, main.color), "{what}");
        let span = &main.spans[0];
        assert_eq!(t.spans.len(), 1, "{what}");
        assert_eq!(
            (t.spans[0].range.clone(), t.spans[0].size, t.spans[0].color),
            (0..1, span.size, span.color),
            "{what}: cỡ và màu chữ phụ phủ cả chuỗi"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Clip ngang của tổ tiên (Codex list-measure-r5 #2)
// ---------------------------------------------------------------------------------------------

/// Một danh sách rộng `list` dp trong `ScrollView` rộng `view` dp: clip của tổ tiên cắt ngang hàng.
struct Narrow {
    view: f32,
    list: f32,
    items: Vec<ListItem<Msg>>,
}

impl Ui for Narrow {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn view(&self) -> Element<Msg> {
        Element::column(vec![
            Element::scroll_view(vec![
                Element::list(ListView::flat(self.items.clone()))
                    .with_key("l")
                    .width(Length::Fixed(self.list)),
            ])
            .with_key("sv")
            .width(Length::Fixed(self.view))
            .height(Length::Fixed(4.0 * ROW)),
        ])
    }
}

/// Codex list-measure-r5 #2, hợp đồng PM chọn (phương án A): tiền tố được giữ theo **clip hiệu lực** (hàng ∩ vùng chữ
/// ∩ clip ngang của tổ tiên), nên clip của tổ tiên không bao giờ cắt giữa một grapheme. Phản ví dụ của Codex: vùng chữ
/// `[8, 72]` giữ đủ chuỗi rộng 56 dp nhưng clip của tổ tiên kết thúc ở 30. Ở đây: danh sách rộng 200 dp trong
/// `ScrollView` rộng 40 dp (thân 14 dp: 7 dp mỗi ký tự; vùng chữ chính bắt đầu ở 8): chữ chính `"abcdefgh"` (56 dp)
/// phải còn đúng `"abcd"` (28 ≤ 32 < 35); chữ cuối hàng (mép phải 192, ngoài clip) không được vẽ; mọi chữ đã vẽ vừa clip
/// của nó (bộ kiểm chung). Clip hẹp hơn một grapheme (`ScrollView` rộng 12 dp: còn 4 dp): không vẽ chữ chính.
#[test]
fn an_ancestor_clip_never_cuts_a_kept_grapheme() {
    for (view, want) in [(40.0, vec!["abcd".to_owned()]), (12.0, Vec::new())] {
        let app = Narrow {
            view,
            list: 200.0,
            items: vec![item("a", "abcdefgh", None, Some("(1)"), None)],
        };
        let mut h = Harness::builder(app, Size::new(240.0, 6.0 * ROW))
            .caret_metrics(Kerning)
            .measure(Kerning)
            .start();
        let list = h.render().clone();
        let row = h
            .layout()
            .nodes()
            .iter()
            .find(|n| n.tag == ENTRY_TAG)
            .expect("có hàng")
            .clone();
        let clip = row.clip.expect("hàng bị clip của tổ tiên cắt");
        assert!(
            row.rect.size.width >= 200.0 - 1e-3 && clip.size.width <= view + 1e-3,
            "tiền đề: hàng {:?} rộng hơn clip {clip:?}",
            row.rect
        );
        let what = format!("ScrollView rộng {view}");
        let check = Check {
            what: &what,
            scale: 1.0,
            tolerance: 1e-3,
            icons: false,
        };
        assert_eq!(check.run(&list, kerned_width), want, "{what}");
    }
}

// ---------------------------------------------------------------------------------------------
// Mô hình ngẫu nhiên
// ---------------------------------------------------------------------------------------------

/// PRNG xorshift64* tự viết (hạt cố định).
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// Tối đa `max` mảnh ngẫu nhiên nối nhau.
    fn mixed(&mut self, max: u64) -> String {
        let n = self.below(max + 1);
        (0..n)
            .map(|_| PIECES[self.below(PIECES.len() as u64) as usize])
            .collect()
    }
}

/// Mảnh chữ: cặp có kerning (`AV`, `To`, `fi`), cặp `" A"` (`Spacey`), Latin, số, tiếng Việt NFC và NFD, emoji ghép, cờ, chữ rộng, dấu cách, ký
/// tự Prepend và dấu tổ hợp đứng riêng.
const PIECES: &[&str] = &[
    "AV",
    "VA",
    "WAVE",
    "To",
    "fi",
    "fi",
    " A",
    "x A",
    "A",
    "V",
    "abc",
    "Hello",
    "WWW",
    " ",
    "  ",
    "0123",
    "(12)",
    "Tiếng",
    "Việt",
    "đường",
    "Nguyễn",
    "Vie\u{323}\u{302}t",
    "e\u{302}\u{301}",
    "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
    "\u{1F1FB}\u{1F1F3}",
    "漢字",
    "\u{600}",
    "\u{301}",
];

/// Theme có pad/gap lẻ (cả mặc định).
fn themes() -> Vec<Theme> {
    [
        (8.0, 4.0),
        (8.25, 4.0),
        (8.6, 0.1),
        (0.1, 1.3),
        (7.3, 0.7),
        (9.4, 2.45),
    ]
    .into_iter()
    .map(|(pad, gap)| {
        let mut theme = Theme::light();
        theme.spacing.sm = pad;
        theme.spacing.xs = gap;
        theme
    })
    .collect()
}

/// `n` danh sách ngẫu nhiên: bề rộng (một phần tư rất hẹp), lề trái lẻ, nhóm có/không tiêu đề, mục có/không huy hiệu
/// (chỉ icon, có chữ), chữ phụ, chữ cuối hàng.
fn random_cases(rng: &mut Rng, n: usize) -> Vec<Case> {
    (0..n)
        .map(|i| {
            let width = match rng.below(4) {
                0 => rng.below(60) as f32,
                _ => 40.0 + rng.below(400) as f32 + rng.below(10) as f32 / 10.0,
            };
            let lead = rng.below(20) as f32 + rng.below(4) as f32 * 0.3;
            let sections = (0..1 + rng.below(2))
                .map(|j| {
                    let items = (0..1 + rng.below(3))
                        .map(|k| {
                            let leading = match rng.below(3) {
                                0 => None,
                                1 => Some(None),
                                _ => Some(Some(rng.mixed(3))),
                            };
                            let primary = rng.mixed(5);
                            let secondary = (rng.below(2) == 0).then(|| rng.mixed(3));
                            let trailing = (rng.below(4) != 0).then(|| rng.mixed(2));
                            item(
                                &format!("i{i}_{j}_{k}"),
                                &primary,
                                secondary.as_deref(),
                                trailing.as_deref(),
                                leading.as_ref().map(|l| l.as_deref()),
                            )
                            .selected(rng.below(5) == 0)
                        })
                        .collect();
                    let section = ListSection::new(format!("s{i}_{j}"), items);
                    if rng.below(2) == 0 {
                        section.title(rng.mixed(3))
                    } else {
                        section
                    }
                })
                .collect();
            Case {
                lead,
                width,
                sections,
            }
        })
        .collect()
}

/// Khoảng hở giữa chữ chính và chữ phụ của danh sách (`SECONDARY_GAP`, riêng của crate): test kiểm nó khớp với chỗ span
/// bắt đầu trong mọi primitive có chữ phụ.
const GAP: &str = "  ";

/// Một hàng đã dựng của danh sách, theo thứ tự dọc.
enum Row<'a> {
    Header(&'a str),
    /// Mục, và nó có nằm trong nhóm có tiêu đề không (thụt vào một icon và khoảng hở).
    Item(&'a ListItem<Msg>, bool),
}

/// Một hàng và `rect` của nó trong layout.
struct Placed<'a> {
    rect: Rect,
    row: Row<'a>,
}

/// Các hàng của `cases` (xếp dọc từ tung độ 0, mỗi hàng cao `ROW`), ghép với `rects` (`rect` của các hàng trong layout,
/// cùng thứ tự: [`render_rows`]).
fn rows_of<'a>(what: &str, cases: &'a [Case], rects: &[Rect]) -> Vec<Placed<'a>> {
    let mut rows = Vec::new();
    for case in cases {
        for section in &case.sections {
            if let Some(title) = &section.title {
                rows.push(Row::Header(title));
            }
            for item in &section.items {
                rows.push(Row::Item(item, section.title.is_some()));
            }
        }
    }
    assert_eq!(rows.len(), rects.len(), "{what}: số hàng trong layout");
    rows.into_iter()
        .zip(rects)
        .enumerate()
        .map(|(i, (row, &rect))| {
            assert!(
                (rect.origin.y - i as f32 * ROW).abs() < 1e-3,
                "{what}: hàng {i} ở {rect:?}"
            );
            Placed { rect, row }
        })
        .collect()
}

/// Lưới pixel của `scale`: **mô hình mép** của hàng (`changes/U-LIST-MEASURE.md`, "Quyết định" 3), viết lại ở đây để
/// tính vùng của đoạn chữ **không** được vẽ (không có clip để đọc).
#[derive(Debug, Clone, Copy)]
struct Grid(f32);

impl Grid {
    fn round(self, v: f32) -> f32 {
        macon_ui::layouts::snap_to_pixel(v, self.0)
    }

    /// Điểm lưới lớn nhất không quá `v`.
    fn down(self, v: f32) -> f32 {
        let s = self.round(v);
        if s > v {
            ((v * self.0).floor() / self.0).min(v)
        } else {
            s
        }
    }

    /// Điểm lưới nhỏ nhất không dưới `v`.
    fn up(self, v: f32) -> f32 {
        let s = self.round(v);
        if s < v {
            ((v * self.0).ceil() / self.0).max(v)
        } else {
            s
        }
    }
}

/// Một đoạn chữ mà vùng đúng bằng chỗ dành cho chữ (chữ chính, chữ huy hiệu, tiêu đề nhóm; chữ cuối hàng thì vùng co theo
/// phần vẽ, nên kiểm ở mô hình trong crate).
struct Segment {
    name: &'static str,
    /// Chuỗi gốc (chữ chính có chữ phụ: chuỗi ghép).
    source: String,
    /// Ranh giới được phép: `≤ limit` (ranh giới của `source[..limit]` đứng một mình: chữ chính khi chữ phụ bị bỏ, Codex
    /// list-measure-r7 #1) hay (có chữ phụ) `> start` (ranh giới của `source`); bỏ phần chỉ có khoảng hở.
    limit: usize,
    start: Option<usize>,
    style: TextStyle,
    /// Vùng `[trái, phải]` theo mô hình mép.
    zone: (f32, f32),
    /// Clip và primitive đã vẽ; `None`: hàng không phát chữ này.
    drawn: Option<(Rect, TextPrimitive)>,
}

/// Số ranh giới tối đa được kiểm cho một đoạn chữ dài (lấy mẫu có hạt cố định, luôn gồm ranh giới kế tiếp).
const SAMPLED: usize = 64;

/// Primitive của tiền tố `..b` của đoạn `s` (span cỡ chú thích cho phần chữ phụ), như danh sách sẽ vẽ.
fn prefix(s: &Segment, b: usize, caption: f32) -> TextPrimitive {
    let mut t = TextPrimitive::new(
        Point::new(0.0, 0.0),
        &s.source[..b],
        Theme::light().colors.on_surface,
        s.style,
    );
    if let Some(start) = s.start.filter(|&st| b > st) {
        t.spans = vec![Span::new(start..b).with_size(caption)];
    }
    t
}

/// Kiểm một đoạn chữ: clip của chữ đã vẽ đúng là vùng của mô hình mép; và **mọi** ranh giới được phép dài hơn phần đã
/// vẽ (đoạn không phát chữ: mọi ranh giới; chuỗi dài: [`SAMPLED`] ranh giới lấy mẫu), đo liền chuỗi bằng `width`, không
/// vừa vùng. Host không đơn điệu (`monotone` sai) chỉ được bảo đảm **cực đại cục bộ**: chỉ kiểm ranh giới kế tiếp. Trả 1
/// nếu đoạn có chỗ (đã kiểm), 0 nếu vùng rộng 0.
fn check_segment(
    what: &str,
    s: &Segment,
    (monotone, caption): (bool, f32),
    width: &mut impl FnMut(&TextPrimitive) -> f32,
) -> usize {
    let name = s.name;
    let (left, right) = s.zone;
    let room = right - left;
    let kept = match &s.drawn {
        Some((clip, t)) => {
            assert!(
                (clip.origin.x - left).abs() < 1e-3
                    && (clip.origin.x + clip.size.width - right).abs() < 1e-3,
                "{what}: {name} {:?}: clip {clip:?} khác vùng [{left}, {right}] của mô hình mép",
                t.text
            );
            assert!(
                s.source.starts_with(&t.text),
                "{what}: {name} vẽ {:?}, không là tiền tố của {:?}",
                t.text,
                s.source
            );
            if let (Some(start), Some(span)) = (s.start, t.spans.first()) {
                assert_eq!(
                    span.range.start, start,
                    "{what}: chữ phụ bắt đầu sau {GAP:?}"
                );
            }
            t.text.len()
        }
        None => 0,
    };
    if room <= 0.0 {
        assert!(s.drawn.is_none(), "{what}: {name} vẽ trong vùng rộng 0");
        return 0;
    }
    let alone = &s.source[..s.limit.min(s.source.len())];
    let mut longer: Vec<usize> = (kept + 1..=s.source.len())
        .filter(|&b| {
            let ok = |text: &str| {
                macon_ui::engine::text_index::is_grapheme_boundary(text, b) == Ok(true)
            };
            if b <= alone.len() {
                ok(alone)
            } else {
                s.start.is_none_or(|st| b > st) && ok(&s.source)
            }
        })
        .collect();
    if !monotone {
        longer.truncate(1);
    } else if longer.len() > SAMPLED {
        let mut rng = Rng(0x5A3F_1E5E_ED00_0001 ^ ((s.source.len() as u64) << 24) ^ kept as u64);
        let mut sample = vec![longer[0]];
        sample.extend((1..SAMPLED).map(|_| longer[rng.below(longer.len() as u64) as usize]));
        longer = sample;
    }
    for b in longer {
        let more = prefix(s, b, caption);
        let w = width(&more);
        assert!(
            w > room - 1e-4,
            "{what}: {name} giữ {kept} byte của {:?} trong vùng {room} dp nhưng {:?} (rộng {w}) cũng vừa",
            s.source,
            more.text
        );
    }
    1
}

/// Bất biến **tối đại** trên display list đã vẽ (Codex list-measure-r3 #1, r4 #2), cho chữ chính, chữ huy hiệu và tiêu đề
/// nhóm của mọi hàng **kể cả khi hàng không phát chữ đó**: vùng của đoạn chữ tính theo mô hình mép (và đối chiếu với clip
/// khi có chữ), rồi [`check_segment`]: host đơn điệu thì không tiền tố nào dài hơn phần đã vẽ vừa vùng (hàng không phát
/// chữ: không tồn tại tiền tố vừa); host không đơn điệu thì tiền tố dài hơn một grapheme không vừa. Hàng đang chọn được bỏ
/// qua (huy hiệu và chữ chính cùng màu). Trả số đoạn chữ đã kiểm.
fn check_maximal(
    what: &str,
    (theme, scale): (&Theme, f32),
    cases: &[Case],
    (list, rects): (&DisplayList, &[Rect]),
    monotone: bool,
    mut width: impl FnMut(&TextPrimitive) -> f32,
) -> usize {
    let body = theme.typography.style_for(TextRole::Body);
    let caption = theme.typography.style_for(TextRole::Caption);
    let colors = &theme.colors;
    let grid = Grid(scale);
    let (pad, gap, icon) = (theme.spacing.sm, theme.spacing.xs, theme.controls.icon_size);
    let after_icon = |x: f32| grid.up((grid.round(x) + icon).max(x + icon) + gap);
    let groups = groups(list);
    let mut checked = 0;
    for placed in rows_of(what, cases, rects) {
        // Chữ đã vẽ của hàng: các clip cao bằng hàng ở tung độ của nó.
        let drawn: Vec<(Rect, &TextPrimitive)> = groups
            .iter()
            .filter_map(|(clip, texts)| clip.map(|c| (c, texts)))
            .filter(|(c, _)| {
                (c.size.height - ROW).abs() < 1e-3
                    && (c.origin.y - placed.rect.origin.y).abs() < 1e-3
            })
            .flat_map(|(c, texts)| texts.iter().map(move |t| (c, t)))
            .collect();
        let pick = |color| {
            drawn
                .iter()
                .find(|(_, t)| t.color == color)
                .map(|(c, t)| (*c, (*t).clone()))
        };
        let left = placed.rect.origin.x;
        let right = grid.down(left + placed.rect.size.width - pad);
        let mut segments = Vec::new();
        match placed.row {
            Row::Header(title) => {
                if !title.is_empty() {
                    segments.push(Segment {
                        name: "tiêu đề",
                        source: title.to_owned(),
                        limit: usize::MAX,
                        start: None,
                        style: caption,
                        zone: (after_icon(left + pad), right),
                        drawn: pick(colors.text_secondary),
                    });
                }
            }
            Row::Item(item, _) if item.selected => continue,
            Row::Item(item, grouped) => {
                let indent = left + pad + if grouped { icon + gap } else { 0.0 };
                let content_start = if item.leading.is_some() {
                    after_icon(indent)
                } else {
                    grid.up(indent)
                };
                let content_right = match pick(colors.text_secondary) {
                    Some((clip, _)) => grid.down(clip.origin.x - gap),
                    None => right,
                };
                let mut main_left = content_start;
                if let Some(text) = item.leading.as_ref().and_then(|b| b.text.clone()) {
                    let full = if text.is_empty() {
                        0.0
                    } else {
                        let whole = Segment {
                            name: "",
                            source: text.clone(),
                            limit: usize::MAX,
                            start: None,
                            style: caption,
                            zone: (0.0, 0.0),
                            drawn: None,
                        };
                        width(&prefix(&whole, text.len(), caption.size))
                    };
                    // Chỗ để cắt huy hiệu: tới hết cả chuỗi + khoảng hở. Huy hiệu không vẽ gì thì không dành chỗ: chữ
                    // chính bắt đầu ở `content_start` (Codex list-measure-r5 #1).
                    let end = grid.up(content_start + full + gap);
                    let drawn = pick(colors.role(ColorRole::Success));
                    if drawn.is_some() {
                        main_left = end;
                    }
                    segments.push(Segment {
                        name: "chữ huy hiệu",
                        source: text,
                        limit: usize::MAX,
                        start: None,
                        style: caption,
                        zone: (content_start, end.min(content_right)),
                        drawn,
                    });
                }
                if !item.primary.is_empty() || item.secondary.is_some() {
                    // Chữ chính rỗng (Codex list-measure-r7 #1): không có chữ chính, chữ phụ đứng một mình (span từ 0).
                    let (source, limit, start) =
                        match item.secondary.as_deref().filter(|s| !s.is_empty()) {
                            Some(secondary) if item.primary.is_empty() => {
                                (secondary.to_owned(), 0, Some(0))
                            }
                            Some(secondary) => (
                                format!("{}{GAP}{secondary}", item.primary),
                                item.primary.len(),
                                Some(item.primary.len() + GAP.len()),
                            ),
                            None => (item.primary.clone(), usize::MAX, None),
                        };
                    segments.push(Segment {
                        name: "chữ chính",
                        source,
                        limit,
                        start,
                        style: body,
                        zone: (main_left, content_right),
                        drawn: pick(colors.on_surface),
                    });
                }
            }
        }
        for s in &segments {
            checked += check_segment(what, s, (monotone, caption.size), &mut width);
        }
    }
    checked
}

/// Mô hình ngẫu nhiên trên **bốn host** (Codex list-measure-r3, r4 #2): `Kerning`, `Spacey`, `Wobbly` (không đơn điệu) và
/// phông thật; sáu theme (pad/gap lẻ) × năm scale. Trên chính primitive đã vẽ, đo liền chuỗi theo host: chữ vừa clip
/// (`Check`) và không bỏ tiền tố nào còn vừa (`check_maximal`: mọi ranh giới với host đơn điệu, kể cả đoạn không phát
/// chữ; ranh giới kế tiếp với `Wobbly`).
#[test]
fn random_rows_on_four_hosts_fit_and_keep_every_grapheme_that_fits() {
    let mut rng = Rng(0x7E57_0F3E_0A57_0003);
    let mut font = real_font();
    for (host, lists) in [
        (Host::Kerning, 10),
        (Host::Spacey, 10),
        (Host::Wobbly, 10),
        (Host::RealFont, 4),
    ] {
        let (mut fit, mut maximal) = (0, 0);
        for (t, theme) in themes().into_iter().enumerate() {
            for scale in SCALES {
                let cases = random_cases(&mut rng, lists);
                let (list, rects) = render_rows(theme, scale, cases.clone(), host);
                let what = format!("{host:?}, theme {t}, scale {scale}");
                let check = Check {
                    what: &what,
                    scale,
                    tolerance: 1e-3,
                    icons: false,
                };
                fit += check.run(&list, |p| host.width(&mut font, p)).len();
                maximal += check_maximal(
                    &what,
                    (&theme, scale),
                    &cases,
                    (&list, &rects),
                    host.monotone(),
                    |p| host.width(&mut font, p),
                );
            }
        }
        assert!(
            fit > 300 && maximal > 150,
            "{host:?}: đủ chữ được kiểm: vừa {fit}, tối đại {maximal}"
        );
    }
}

/// Mô hình ngẫu nhiên với host giả `Kerning`: sáu theme (pad/gap lẻ) × năm scale × 16 danh sách ngẫu nhiên.
#[test]
fn random_rows_with_a_kerning_host_fit_their_drawn_clips() {
    let mut rng = Rng(0xC0DE_CAFE_F00D_0001);
    let mut total = 0;
    for (t, theme) in themes().into_iter().enumerate() {
        for scale in SCALES {
            let cases = random_cases(&mut rng, 16);
            let list = render(theme, scale, cases, Host::Kerning);
            let what = format!("theme {t}, scale {scale}");
            let check = Check {
                what: &what,
                scale,
                tolerance: 1e-3,
                icons: false,
            };
            total += check.run(&list, kerned_width).len();
        }
    }
    assert!(total > 1000, "đủ chữ được kiểm: {total}");
}

/// Mô hình ngẫu nhiên với phông thật: đo lại primitive bằng chính bố cục có span của engine (`layout_text`).
#[test]
fn random_rows_with_a_real_font_fit_their_drawn_clips() {
    let mut rng = Rng(0x5EED_0F11_CE5A_0002);
    let mut font = real_font();
    let mut total = 0;
    for (t, theme) in themes().into_iter().enumerate() {
        for scale in SCALES {
            let cases = random_cases(&mut rng, 6);
            let list = render(theme, scale, cases, Host::RealFont);
            let what = format!("theme {t}, scale {scale}");
            let check = Check {
                what: &what,
                scale,
                tolerance: 1e-3,
                icons: false,
            };
            total += check
                .run(&list, |p| {
                    font.layout_text(&p.text, &p.style, &p.spans)
                        .expect("dàn được chữ đã vẽ")
                        .size()
                        .width
                })
                .len();
        }
    }
    assert!(total > 200, "đủ chữ được kiểm: {total}");
}
