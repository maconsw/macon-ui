//! Mô hình tham chiếu **độc lập** cho chữ của `ListView` (U-LIST-MEASURE, Codex list-measure-r2): dựng hàng qua `UiApp`
//! (`Harness`), rồi chỉ đọc **display list đã vẽ**. Với mỗi `TextPrimitive` và clip của nó, mô hình đo lại **chính chuỗi
//! và span của primitive** bằng host (không dùng bảng mà danh sách đã dùng để cắt) và đòi:
//!
//! - gốc chữ không trước mép trái clip; với vùng chữ của hàng (clip cao bằng hàng), gốc **trùng** mép trái clip;
//! - mép phải của chữ (gốc + bề rộng đo lại) không quá mép phải clip;
//! - các vùng clip đã vẽ (ô icon, vùng chữ) không giao nhau theo pixel đã snap.
//!
//! Hai host: `Kerning`, host giả có kerning theo cặp ký tự, nên vị trí con trỏ trong cả chuỗi khác bề rộng của tiền tố
//! đứng riêng (`AV`: bảng `[0, 6, 14]`, `A` đứng riêng rộng 8: phản ví dụ của Codex list-measure-r2 #1); và phông thật
//! đi kèm repo (Be Vietnam Pro), đo lại bằng `TextSystem::layout_text` với span của primitive (bố cục mà engine vẽ).

use macon_ui::components::Element;
use macon_ui::engine::display_list::{ClipShape, DisplayList, Primitive, TextPrimitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::text::{TextStyle, TextSystem};
use macon_ui::icons::Icon;
use macon_ui::layouts::Length;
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

/// Khung đã vẽ của `cases` với `theme` ở `scale`; `kerning`: host có `CaretMetrics` giả `Kerning` (không thì đo bằng
/// phông thật qua `measure_text`).
fn render(theme: Theme, scale: f32, cases: Vec<Case>, kerning: bool) -> DisplayList {
    let width = cases.iter().map(|c| c.lead + c.width).fold(0.0, f32::max) + 16.0;
    let height = cases.iter().map(|c| c.rows() as f32 * ROW).sum::<f32>() + 16.0;
    let app = Lists { theme, cases };
    let builder = Harness::builder(app, Size::new(width, height)).scale(scale);
    let mut h = if kerning {
        builder.caret_metrics(Kerning).start()
    } else {
        builder.measure(real_font()).start()
    };
    h.render().clone()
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
    let list = render(Theme::light(), 1.0, cases, true);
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
    let list = render(theme, 1.0, cases, true);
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
            let list = render(theme, scale, cases, true);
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

/// Mảnh chữ: cặp có kerning (`AV`, `To`, `fi`), Latin, số, tiếng Việt NFC và NFD, emoji ghép, cờ, chữ rộng, dấu cách, ký
/// tự Prepend và dấu tổ hợp đứng riêng.
const PIECES: &[&str] = &[
    "AV",
    "VA",
    "WAVE",
    "To",
    "fi",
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

/// Mô hình ngẫu nhiên với host giả `Kerning`: sáu theme (pad/gap lẻ) × năm scale × 16 danh sách ngẫu nhiên.
#[test]
fn random_rows_with_a_kerning_host_fit_their_drawn_clips() {
    let mut rng = Rng(0xC0DE_CAFE_F00D_0001);
    let mut total = 0;
    for (t, theme) in themes().into_iter().enumerate() {
        for scale in SCALES {
            let cases = random_cases(&mut rng, 16);
            let list = render(theme, scale, cases, true);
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
            let list = render(theme, scale, cases, false);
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
