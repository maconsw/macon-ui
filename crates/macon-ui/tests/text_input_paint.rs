//! Test vẽ của `TextInput` (U8b, sửa r1): hai đường vẽ cùng một ô, qua `paint` công khai (không có state soạn thảo) và
//! qua `UiApp` (có `TextEditState`), phải cho cùng chữ và cùng màu theo nền hiệu lực.
//!
//! - Chữ hiển thị: ký tự điều khiển không hiện, giá trị dài bị cắt theo `max_len` ở ranh giới grapheme (một quy tắc,
//!   `text_edit::normalized`, cho cả hai đường).
//!
//! Thuần CPU: đo giả 0,5 em/ký tự, không font, không GPU.

use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive, TextPrimitive};
use macon_ui::engine::geometry::{Color, Size};
use macon_ui::layouts::{FixedAdvanceMeasure, LayoutInput, LayoutTree, Length, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{Ui, UiRuntime};
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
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

/// Chữ và màu của mọi đoạn chữ.
fn shown(list: &DisplayList) -> Vec<(String, Color)> {
    texts(list).into_iter().map(|t| (t.text, t.color)).collect()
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
}

impl Case {
    fn new(value: &str) -> Self {
        Self {
            value: value.to_owned(),
            placeholder: "gợi ý".to_owned(),
            max_len: None,
        }
    }

    fn max_len(mut self, n: usize) -> Self {
        self.max_len = Some(n);
        self
    }

    fn input<Msg: Clone + 'static>(&self, on_change: fn(String) -> Msg) -> Element<Msg> {
        let mut t = TextInput::new(self.value.clone(), on_change).placeholder(&self.placeholder);
        if let Some(n) = self.max_len {
            t = t.max_len(n);
        }
        Element::text_input(t)
            .with_key("in")
            .width(Length::Fixed(200.0))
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
                let mut case = Case::new(value);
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

// ---------------------------------------------------------------------------------------------
// Ngẫu nhiên: hai đường cho cùng chữ với giá trị, `max_len` và theme bất kỳ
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

/// Grapheme ghép sẵn, ký tự điều khiển và ký tự rỗng bề rộng.
const PIECES: [&str; 14] = [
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
];

#[test]
fn random_specs_draw_the_same_text_and_colors_on_both_paths() {
    let mut rng = SplitMix64(0x7061_696e_7470_6174);
    for _ in 0..300 {
        let value: String = (0..rng.below(14))
            .map(|_| PIECES[rng.below(PIECES.len())])
            .collect();
        let mut case = Case::new(&value);
        if rng.below(3) != 0 {
            case.max_len = Some(rng.below(8));
        }
        let theme = Theme::light();
        let theme = if rng.below(2) == 0 {
            theme
        } else {
            Theme::dark()
        };
        assert_eq!(
            shown(&direct(&case, &theme)),
            shown(&via_app(&case, &theme)),
            "{case:?}"
        );
    }
}
