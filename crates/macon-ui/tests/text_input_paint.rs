//! Test vẽ của `TextInput` (U8b, sửa r1): hai đường vẽ cùng một ô, qua `paint` công khai (không có state soạn thảo) và
//! qua `UiApp` (có `TextEditState`), phải cho cùng chữ và cùng màu theo nền hiệu lực.
//!
//! - Chữ hiển thị: ký tự điều khiển không hiện, giá trị dài bị cắt theo `max_len` ở ranh giới grapheme (một quy tắc,
//!   `text_edit::normalized`, cho cả hai đường).
//! - Màu: chữ, con trỏ, gạch chân, chữ gợi ý, vùng chọn và viền theo nền hiệu lực của ô (`Painter::backdrop_over` /
//!   `text_color_over`, cùng hàm với `Label` và `Button`); `.color(..)` tường minh đè lên chữ và con trỏ.
//!
//! Thuần CPU: đo giả 0,5 em/ký tự, không font, không GPU.

use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::display_list::{DisplayList, Primitive, RectPrimitive, TextPrimitive};
use macon_ui::engine::geometry::{Color, Size};
use macon_ui::layouts::{FixedAdvanceMeasure, LayoutInput, LayoutTree, Length, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{Ui, UiRuntime};
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::Harness;
use macon_ui::themes::{ColorRole, Theme};
use macon_ui::widgets::text_input::TextInput;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 120.0,
};

/// Mọi lệnh vẽ, kể cả trong nhóm clip.
fn flat(list: &DisplayList) -> Vec<Primitive> {
    let mut out = Vec::new();
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => out.extend(flat(group.content())),
            other => out.push(other.clone()),
        }
    }
    out
}

fn texts(list: &DisplayList) -> Vec<TextPrimitive> {
    flat(list)
        .into_iter()
        .filter_map(|p| match p {
            Primitive::Text(t) => Some(t),
            _ => None,
        })
        .collect()
}

fn rects(list: &DisplayList) -> Vec<RectPrimitive> {
    flat(list)
        .into_iter()
        .filter_map(|p| match p {
            Primitive::Rect(r) => Some(r),
            _ => None,
        })
        .collect()
}

/// Chữ và màu của mọi đoạn chữ.
fn shown(list: &DisplayList) -> Vec<(String, Color)> {
    texts(list).into_iter().map(|t| (t.text, t.color)).collect()
}

fn faded(theme: &Theme, c: Color) -> Color {
    Color::new(c.r, c.g, c.b, c.a * theme.colors.state_layers.disabled)
}

// ---------------------------------------------------------------------------------------------
// Một ô, hai đường vẽ
// ---------------------------------------------------------------------------------------------

/// Mô tả một ô thử.
#[derive(Debug, Clone)]
struct Case {
    value: String,
    placeholder: String,
    max_len: Option<usize>,
    surface: SurfaceRole,
    color: Option<ColorRole>,
    disabled: bool,
}

impl Case {
    fn new(value: &str) -> Self {
        Self {
            value: value.to_owned(),
            placeholder: "gợi ý".to_owned(),
            max_len: None,
            surface: SurfaceRole::None,
            color: None,
            disabled: false,
        }
    }

    fn max_len(mut self, n: usize) -> Self {
        self.max_len = Some(n);
        self
    }

    fn surface(mut self, s: SurfaceRole) -> Self {
        self.surface = s;
        self
    }

    fn color(mut self, c: ColorRole) -> Self {
        self.color = Some(c);
        self
    }

    fn disabled(mut self) -> Self {
        self.disabled = true;
        self
    }

    fn input<Msg: Clone + 'static>(&self, on_change: fn(String) -> Msg) -> Element<Msg> {
        let mut t = TextInput::new(self.value.clone(), on_change).placeholder(&self.placeholder);
        if let Some(n) = self.max_len {
            t = t.max_len(n);
        }
        let mut el = Element::text_input(t)
            .with_key("in")
            .width(Length::Fixed(200.0))
            .surface(self.surface)
            .disabled(self.disabled);
        if let Some(c) = self.color {
            el = el.color(c);
        }
        el
    }
}

/// Đường `paint` công khai: layout thật (đo giả), runtime đã reconcile, KHÔNG có khung soạn thảo.
fn direct(case: &Case, theme: &Theme) -> DisplayList {
    let root: Element<()> = Element::column(vec![case.input(|_| ())]);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("reconcile");
    let tree: LayoutTree = layout(
        &root,
        &LayoutInput::new(VIEWPORT, 1.0, theme),
        &mut FixedAdvanceMeasure::new(0.5),
        &runtime,
    )
    .expect("layout");
    paint(&root, &tree, &runtime, &PaintInput::new(theme, 1.0)).expect("paint")
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Change(String),
}

struct App {
    case: Case,
    theme: Theme,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, _msg: Msg) {}

    fn view(&self) -> Element<Msg> {
        Element::column(vec![self.case.input(Msg::Change)])
    }

    fn theme(&self) -> Theme {
        self.theme
    }
}

fn app_harness(case: &Case, theme: &Theme) -> Harness<App> {
    Harness::new(
        App {
            case: case.clone(),
            theme: *theme,
        },
        VIEWPORT,
    )
}

/// Đường `UiApp`, ô chưa focus.
fn via_app(case: &Case, theme: &Theme) -> DisplayList {
    app_harness(case, theme).presented().expect("đã vẽ").clone()
}

/// Đường `UiApp`, ô đang focus (Tab) và (nếu có chữ) chọn hết: có con trỏ và vùng chọn.
fn via_app_focused(case: &Case, theme: &Theme) -> DisplayList {
    let mut h = app_harness(case, theme);
    h.key(macon_ui::engine::input::NamedKey::Tab);
    if !case.value.is_empty() {
        h.press("Ctrl+A");
    }
    assert!(h.focused().is_some(), "ô phải đang focus");
    h.presented().expect("đã vẽ").clone()
}

/// Chữ của `Label` đặt trên cùng nền: màu chuẩn của quy tắc "chữ theo nền" mà ô phải theo (không viết quy tắc thứ hai).
fn label_text_color(surface: SurfaceRole, theme: &Theme) -> Color {
    let root: Element<()> = Element::column(vec![Element::label("x").surface(surface)]);
    let mut runtime = UiRuntime::new();
    runtime.reconcile(&root).expect("reconcile");
    let tree = layout(
        &root,
        &LayoutInput::new(VIEWPORT, 1.0, theme),
        &mut FixedAdvanceMeasure::new(0.5),
        &runtime,
    )
    .expect("layout");
    let list = paint(&root, &tree, &runtime, &PaintInput::new(theme, 1.0)).expect("paint");
    texts(&list).first().expect("nhãn có chữ").color
}

fn themes() -> [Theme; 2] {
    [Theme::light(), Theme::dark()]
}

// ---------------------------------------------------------------------------------------------
// (1) Chữ hiển thị: một quy tắc cho cả hai đường
// ---------------------------------------------------------------------------------------------

#[test]
fn direct_paint_hides_control_characters() {
    let theme = Theme::light();
    let list = direct(&Case::new("ab\ncd\te\u{7f}f\r"), &theme);
    assert_eq!(
        shown(&list).into_iter().map(|(s, _)| s).collect::<Vec<_>>(),
        ["abcdef"]
    );
}

#[test]
fn direct_paint_truncates_to_max_len() {
    let theme = Theme::light();
    let list = direct(&Case::new("abcd").max_len(2), &theme);
    assert_eq!(shown(&list)[0].0, "ab");
}

/// Ranh giới grapheme: chữ Việt dựng sẵn và tổ hợp (NFD), cụm emoji ZWJ, cờ (hai ký tự vùng) không bị cắt giữa chừng.
#[test]
fn truncation_never_splits_a_grapheme() {
    let theme = Theme::light();
    let nfd = "e\u{0323}\u{0302}"; // ệ tổ hợp: một grapheme, ba điểm mã
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let flag = "\u{1F1FB}\u{1F1F3}";
    let cases: Vec<(String, usize, String)> = vec![
        (format!("{nfd}x"), 1, nfd.to_owned()),
        (format!("{nfd}{nfd}{nfd}"), 2, format!("{nfd}{nfd}")),
        (format!("{family}a"), 1, family.to_owned()),
        (format!("a{family}b"), 2, format!("a{family}")),
        (format!("{flag}{flag}"), 1, flag.to_owned()),
        ("Việt Nam".to_owned(), 4, "Việt".to_owned()),
        ("abc".to_owned(), 0, String::new()),
    ];
    for (value, max, want) in cases {
        let list = direct(&Case::new(&value).max_len(max), &theme);
        let got: String = shown(&list)
            .into_iter()
            .filter(|(s, _)| s != "gợi ý")
            .map(|(s, _)| s)
            .collect();
        assert_eq!(got, want, "{value:?} cắt còn {max} grapheme");
    }
}

/// Ký tự điều khiển bị loại TRƯỚC khi đếm: `a\nb` với `max_len(2)` còn `ab`, không phải `a`.
#[test]
fn controls_are_stripped_before_counting_graphemes() {
    let theme = Theme::light();
    let list = direct(&Case::new("a\nb\tc").max_len(2), &theme);
    assert_eq!(shown(&list)[0].0, "ab");
}

/// Giá trị chỉ có ký tự điều khiển (hoặc `max_len(0)`) hiển thị như rỗng: chữ gợi ý.
#[test]
fn a_value_that_normalises_to_nothing_shows_the_placeholder() {
    let theme = Theme::light();
    for case in [Case::new("\n\t"), Case::new("abc").max_len(0)] {
        let list = direct(&case, &theme);
        assert_eq!(
            shown(&list),
            [("gợi ý".to_owned(), theme.colors.text_secondary)],
            "{case:?}"
        );
    }
}

/// Hai đường cho cùng danh sách chữ và màu (ô chưa focus: không con trỏ, không vùng chọn).
#[test]
fn direct_paint_and_uiapp_draw_the_same_text_and_colors() {
    let nfd = "e\u{0323}\u{0302}";
    let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
    let values = [
        "".to_owned(),
        "abc".to_owned(),
        "a\nb\tc".to_owned(),
        "\n".to_owned(),
        "Việt Nam".to_owned(),
        format!("{nfd}{nfd}x{family}y"),
        format!("{family}{family}"),
        "tab\there\u{7f}".to_owned(),
    ];
    for theme in themes() {
        for value in &values {
            for max in [None, Some(0), Some(1), Some(2), Some(3), Some(50)] {
                for surface in [SurfaceRole::None, SurfaceRole::Primary] {
                    let mut case = Case::new(value).surface(surface);
                    case.max_len = max;
                    assert_eq!(
                        shown(&direct(&case, &theme)),
                        shown(&via_app(&case, &theme)),
                        "{case:?}"
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// (2) Màu theo nền hiệu lực
// ---------------------------------------------------------------------------------------------

const SURFACES: [SurfaceRole; 6] = [
    SurfaceRole::None,
    SurfaceRole::Surface,
    SurfaceRole::SurfaceVariant,
    SurfaceRole::Background,
    SurfaceRole::Primary,
    SurfaceRole::Selection,
];

/// Nền của ô: `None` nghĩa là `surface` (nền mặc định của ô).
fn effective(surface: SurfaceRole) -> SurfaceRole {
    match surface {
        SurfaceRole::None => SurfaceRole::Surface,
        s => s,
    }
}

/// Chữ của ô trên mọi nền bằng chữ của `Label` trên nền đó, ở cả hai đường và cả hai theme.
#[test]
fn text_color_follows_the_effective_surface_like_a_label() {
    for theme in themes() {
        for surface in SURFACES {
            let want = label_text_color(effective(surface), &theme);
            let case = Case::new("abc").surface(surface);
            assert_eq!(
                shown(&direct(&case, &theme)),
                [("abc".to_owned(), want)],
                "paint trực tiếp, {surface:?}, {:?}",
                theme.mode
            );
            assert_eq!(
                shown(&via_app(&case, &theme)),
                [("abc".to_owned(), want)],
                "UiApp, {surface:?}, {:?}",
                theme.mode
            );
        }
    }
}

/// Sự cố gốc: nền `Primary` của theme sáng (#1A56DB) phải có chữ `on_primary` (#FFFFFF), không phải `on_surface`.
#[test]
fn text_on_a_primary_input_uses_on_primary() {
    for theme in themes() {
        let case = Case::new("abc").surface(SurfaceRole::Primary);
        for list in [direct(&case, &theme), via_app(&case, &theme)] {
            assert_eq!(shown(&list)[0].1, theme.colors.on_primary);
        }
    }
}

#[test]
fn an_explicit_color_wins_on_both_paths() {
    for theme in themes() {
        for surface in [SurfaceRole::None, SurfaceRole::Primary] {
            let case = Case::new("abc").surface(surface).color(ColorRole::Error);
            let want = theme.colors.error;
            assert_eq!(shown(&direct(&case, &theme))[0].1, want);
            assert_eq!(shown(&via_app(&case, &theme))[0].1, want);
        }
    }
}

/// Chữ gợi ý: `text_secondary` trên ba nền thường (đã audit), màu "trên" nền trên `Primary`/`Selection`.
#[test]
fn placeholder_follows_the_effective_surface() {
    for theme in themes() {
        for surface in SURFACES {
            let case = Case::new("").surface(surface);
            let want = match effective(surface) {
                SurfaceRole::Primary | SurfaceRole::Selection => {
                    label_text_color(effective(surface), &theme)
                }
                _ => theme.colors.text_secondary,
            };
            for list in [direct(&case, &theme), via_app(&case, &theme)] {
                assert_eq!(
                    shown(&list),
                    [("gợi ý".to_owned(), want)],
                    "{surface:?}, {:?}",
                    theme.mode
                );
            }
        }
    }
}

/// Caret, vùng chọn và viền theo nền hiệu lực (đường `UiApp`, ô đang focus có chọn hết).
#[test]
fn caret_selection_and_border_follow_the_effective_surface() {
    for theme in themes() {
        for surface in SURFACES {
            let case = Case::new("abc").surface(surface);
            let list = via_app_focused(&case, &theme);
            let on = label_text_color(effective(surface), &theme);
            let plain = matches!(
                effective(surface),
                SurfaceRole::Background | SurfaceRole::Surface | SurfaceRole::SurfaceVariant
            );
            let all = rects(&list);
            let ctx = format!("{surface:?}, {:?}", theme.mode);
            // Nền + viền của ô.
            let body = all
                .iter()
                .find(|r| {
                    r.border
                        .is_some_and(|b| b.width == theme.controls.outline_width)
                })
                .unwrap_or_else(|| panic!("ô có viền: {ctx}"));
            let border = body.border.unwrap().color;
            assert_eq!(
                border,
                if plain { theme.colors.outline } else { on },
                "{ctx}"
            );
            // Con trỏ: hộp 1 dp × một dòng, cùng màu chữ.
            let caret = all
                .iter()
                .find(|r| r.rect.size.width == 1.0 && r.rect.size.height > 10.0)
                .unwrap_or_else(|| panic!("có con trỏ: {ctx}"));
            assert_eq!(caret.fill, on, "con trỏ: {ctx}");
            // Vùng chọn: rect đặc ở trong ô, không phải nền, viền hay con trỏ.
            let want_selection = if plain {
                theme.colors.selection
            } else {
                Color::new(on.r, on.g, on.b, on.a * theme.colors.state_layers.pressed)
            };
            assert!(
                all.iter().any(|r| r.border.is_none()
                    && r.fill == want_selection
                    && r.rect.size.width > 1.0),
                "vùng chọn {want_selection:?}: {ctx}"
            );
        }
    }
}

/// Gạch chân preedit cùng màu chữ của nền hiệu lực.
#[test]
fn the_preedit_underline_follows_the_effective_surface() {
    for theme in themes() {
        let case = Case::new("Việt ").surface(SurfaceRole::Primary);
        let mut h = app_harness(&case, &theme);
        h.key(macon_ui::engine::input::NamedKey::Tab);
        h.ime_preedit("Nam", Some((3, 3)));
        let list = h.presented().expect("đã vẽ");
        let underline = rects(list)
            .into_iter()
            .find(|r| r.border.is_none() && r.rect.size.height <= 2.0 && r.rect.size.width > 2.0)
            .expect("gạch chân preedit");
        assert_eq!(underline.fill, theme.colors.on_primary);
    }
}

/// Vô hiệu: mọi màu của ô nhạt đi đúng một lần (không nhạt hai lần).
#[test]
fn a_disabled_input_fades_text_and_border_once() {
    for theme in themes() {
        for surface in [SurfaceRole::None, SurfaceRole::Primary] {
            let case = Case::new("abc").surface(surface).disabled();
            let on = label_text_color(effective(surface), &theme);
            let want = faded(&theme, Color::new(on.r, on.g, on.b, 1.0));
            // `Label` trên nền này chưa vô hiệu: `on` là màu đầy; chữ ô vô hiệu là `on` nhạt một lần.
            for list in [direct(&case, &theme), via_app(&case, &theme)] {
                let text = shown(&list)[0].1;
                assert_eq!(text, want, "{surface:?}, {:?}", theme.mode);
                let border = rects(&list)
                    .iter()
                    .find_map(|r| r.border)
                    .expect("viền")
                    .color;
                let plain = matches!(effective(surface), SurfaceRole::Surface);
                let raw = if plain { theme.colors.outline } else { on };
                assert_eq!(border, faded(&theme, raw), "{surface:?}");
            }
        }
    }
}

/// Audit tương phản: chữ và chữ gợi ý của ô trên nền `Primary` (và các nền khác) đạt chuẩn ở cả hai đường, hai theme.
#[test]
fn contrast_audit_passes_on_every_surface_and_both_paths() {
    for theme in themes() {
        for surface in SURFACES {
            for value in ["Việt Nam", ""] {
                let case = Case::new(value).surface(surface);
                for (path, list) in [
                    ("paint trực tiếp", direct(&case, &theme)),
                    ("UiApp", via_app(&case, &theme)),
                ] {
                    let issues = audit_text_contrast(&list, theme.colors.background);
                    assert!(
                        issues.is_empty(),
                        "{path}, {surface:?}, {value:?}, {:?}: {issues:?}",
                        theme.mode
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Ngẫu nhiên: hai đường cho cùng chữ và màu với giá trị, `max_len`, nền và theme bất kỳ
// ---------------------------------------------------------------------------------------------

/// PRNG SplitMix64 (hạt cố định).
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
}

/// Grapheme ghép sẵn, ký tự điều khiển, ngắt dòng/đoạn (UAX #14 BK, CR, LF, NL) và ký tự rỗng bề rộng.
const PIECES: [&str; 20] = [
    "a",
    "Z",
    "ệ",
    "e\u{0323}\u{0302}",
    "e\u{0301}",
    "\u{1F44D}",
    "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}",
    "\u{1F1FB}\u{1F1F3}",
    " ",
    "\n",
    "\t",
    "\r\n",
    "\u{7f}",
    "\u{0}",
    "\r",
    "\u{b}",
    "\u{c}",
    "\u{85}",
    "\u{2028}",
    "\u{2029}",
];

/// Ngắt bắt buộc của UAX #14 (lớp BK, CR, LF, NL), liệt kê tay (oracle độc lập với mã).
const MANDATORY_BREAKS: [char; 7] = [
    '\u{a}', '\u{b}', '\u{c}', '\u{d}', '\u{85}', '\u{2028}', '\u{2029}',
];

/// Mọi chữ phát ra renderer là một dòng: không ký tự điều khiển, không ngắt bắt buộc.
fn assert_single_line(list: &DisplayList, ctx: &str) {
    for t in texts(list) {
        assert!(
            !t.text
                .chars()
                .any(|c| c.is_control() || MANDATORY_BREAKS.contains(&c)),
            "{ctx}: renderer nhận {:?}",
            t.text
        );
    }
}

fn random_text(rng: &mut SplitMix64, max: usize) -> String {
    (0..rng.below(max))
        .map(|_| PIECES[rng.below(PIECES.len())])
        .collect()
}

#[test]
fn random_specs_draw_the_same_text_and_colors_on_both_paths() {
    let mut rng = SplitMix64(0x7061_696e_7470_6174);
    for i in 0..300 {
        let value = random_text(&mut rng, 14);
        let mut case = Case::new(&value).surface(SURFACES[rng.below(SURFACES.len())]);
        // Codex u8b-r9 #2: chữ gợi ý cũng sinh từ cùng bảng (có ngắt dòng/đoạn).
        case.placeholder = random_text(&mut rng, 6);
        if rng.below(3) != 0 {
            case.max_len = Some(rng.below(8));
        }
        if rng.below(4) == 0 {
            case = case.color(ColorRole::Error);
        }
        if rng.below(5) == 0 {
            case = case.disabled();
        }
        let theme = Theme::light();
        let theme = if rng.below(2) == 0 {
            theme
        } else {
            Theme::dark()
        };
        let direct_list = direct(&case, &theme);
        let app_list = via_app(&case, &theme);
        assert_single_line(&direct_list, &format!("paint công khai {case:?}"));
        assert_single_line(&app_list, &format!("UiApp {case:?}"));
        assert_eq!(shown(&direct_list), shown(&app_list), "{case:?}");
        // Preedit của IME (ô đang focus, chuỗi bất kỳ của cùng bảng) qua `UiApp`.
        if i % 3 == 0 && !case.disabled {
            let preedit = random_text(&mut rng, 6);
            let mut h = app_harness(&case, &theme);
            h.key(macon_ui::engine::input::NamedKey::Tab);
            h.ime_preedit(&preedit, None);
            let list = h.presented().expect("đã vẽ").clone();
            assert_single_line(&list, &format!("preedit {preedit:?} {case:?}"));
        }
    }
}

/// Codex u8b-r9 #2: chữ gợi ý và chữ chính có ngắt dòng/đoạn (LF, CR, VT, FF, NEL, U+2028, U+2029) tới renderer thành
/// một dòng, trên cả đường `paint` công khai lẫn `UiApp`.
#[test]
fn line_breaks_in_the_value_and_placeholder_never_reach_the_renderer() {
    let theme = Theme::light();
    let breaks = "1\n2\r3\u{b}4\u{c}5\u{85}6\u{2028}7\u{2029}8";
    let mut empty = Case::new("");
    empty.placeholder = breaks.to_owned();
    for (case, want) in [(Case::new(breaks), "12345678"), (empty, "12345678")] {
        for (path, list) in [
            ("paint công khai", direct(&case, &theme)),
            ("UiApp", via_app(&case, &theme)),
        ] {
            assert_single_line(&list, path);
            assert_eq!(
                shown(&list).into_iter().map(|(s, _)| s).collect::<Vec<_>>(),
                [want],
                "{path} {case:?}"
            );
        }
    }
}

/// Codex u8b-r9 #2: preedit có ngắt dòng/đoạn tới renderer thành một dòng (qua `UiApp`).
#[test]
fn line_breaks_in_a_preedit_never_reach_the_renderer() {
    let theme = Theme::light();
    let mut h = app_harness(&Case::new("ab"), &theme);
    h.key(macon_ui::engine::input::NamedKey::Tab);
    h.ime_preedit("x\u{2028}y\nz\u{85}", Some((0, 1)));
    let list = h.presented().expect("đã vẽ").clone();
    assert_single_line(&list, "preedit");
    assert_eq!(
        shown(&list).into_iter().map(|(s, _)| s).collect::<Vec<_>>(),
        ["abxyz"]
    );
}
