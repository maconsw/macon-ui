//! Test đơn vị của `TextArea`: quy tắc ngắt dòng mềm so với một mô hình tham chiếu viết lại độc lập (ngẫu nhiên, seed cố
//! định), biên của bề rộng (NaN, 0, âm, vô hạn), bảng dòng của một đoạn, tập đích preedit, hiệu lực của cột mong muốn, và
//! số đoạn được đo / ngắt lại khi gõ (bộ đếm xác định của luồng test, không đo thời gian).

use super::*;
use crate::components::Element;
use crate::engine::geometry::Size;
use crate::engine::input::{ButtonState, Modifiers};
use crate::engine::platform::PlatformEvent;
use crate::runtime::Ui;
use crate::testing::Harness;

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

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len())]
    }
}

/// Bề rộng của một ký tự trong bản đo thử (số nguyên nhỏ: cộng dồn chính xác).
fn char_w(c: char) -> f32 {
    match c {
        ' ' | '\u{a0}' => 4.0,
        '\u{3000}' => 14.0,
        '\u{200b}' | '\u{200d}' | '\u{301}' | '\u{fe0f}' => 0.0,
        c if c.is_ascii() => 7.0,
        _ => 12.0,
    }
}

/// Hoành độ của byte `b`: tổng bề rộng các ký tự trước nó; tab nhảy tới mốc kế tiếp (mỗi mốc 8 dấu cách) tính từ đầu `text`.
fn model_x(text: &str, b: usize) -> f32 {
    text[..b].chars().fold(0.0, |x, c| match c {
        '\t' => ((x / 32.0).floor() + 1.0) * 32.0,
        c => x + char_w(c),
    })
}

/// Bản đo con trỏ theo [`model_x`].
struct Widths;

impl CaretMetrics for Widths {
    fn caret_positions(&mut self, text: &str, _style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        stops.iter().map(|&b| model_x(text, b)).collect()
    }
}

fn style() -> TextStyle {
    TextStyle::new(14.0)
}

fn stops_of(text: &str) -> CaretStops {
    CaretStops::measure(&mut Widths, text, &style())
}

const ALPHABET: &[&str] = &[
    "a",
    "b",
    "W",
    " ",
    " ",
    "\u{a0}",
    "\u{3000}",
    "\u{200b}",
    "e\u{301}",
    "ệ",
    "👩\u{200d}💻",
    "-",
];

fn random_para(rng: &mut Rng, max: usize) -> String {
    let n = rng.below(max + 1);
    (0..n).map(|_| rng.pick(ALPHABET)).collect()
}

/// Mô hình tham chiếu của cơ hội ngắt dòng: grapheme chỉ gồm khoảng trắng ngắt được của bảng chữ thử, hoặc chứa U+200B.
fn model_breaks(g: &str) -> bool {
    g.contains('\u{200b}')
        || (!g.is_empty() && g.chars().all(|c| matches!(c, ' ' | '\u{3000}' | '\t')))
}

/// Mô hình tham chiếu của [`wrap_lines`], viết lại bằng tìm kiếm vét cạn (O(n²)): mỗi dòng mềm lấy điểm ngắt **xa nhất**
/// thoả quy tắc, tính hoành độ lại từ chữ (không qua bảng).
fn model_wrap(text: &str, bounds: &[usize], wrap: Wrap, width: Option<f32>) -> Vec<usize> {
    let mut starts = vec![0];
    let Some(w) = width.filter(|w| w.is_finite() && *w > 0.0) else {
        return starts;
    };
    // Bề rộng của s..e khi vẽ thành một dòng riêng (mốc tab tính từ s).
    let x = |s: usize, e: usize| model_x(&text[bounds[s]..], bounds[e] - bounds[s]);
    let g = |i: usize| &text[bounds[i - 1]..bounds[i]];
    let last = bounds.len() - 1;
    // Bề rộng của s..e không tính khoảng trắng treo ở cuối.
    let trimmed = |s: usize, e: usize| {
        let mut k = e;
        while k > s && model_breaks(g(k)) {
            k -= 1;
        }
        x(s, k)
    };
    let anywhere = |s: usize| {
        (s + 1..=last)
            .filter(|&e| x(s, e) <= w)
            .max()
            .unwrap_or(s + 1)
    };
    let mut s = 0;
    loop {
        let next = match wrap {
            Wrap::None => None,
            Wrap::Anywhere => (x(s, last) > w).then(|| anywhere(s)),
            Wrap::Word => (trimmed(s, last) > w).then(|| {
                (s + 1..=last)
                    .filter(|&e| model_breaks(g(e)) && trimmed(s, e) <= w)
                    .max()
                    .unwrap_or_else(|| anywhere(s))
            }),
        };
        match next {
            // Mỗi dòng mềm có ít nhất một grapheme: ngắt tại cuối đoạn không mở dòng mới.
            Some(e) if e < last => {
                starts.push(bounds[e]);
                s = e;
            }
            _ => return starts,
        }
    }
}

const WIDTHS: &[f32] = &[f32::MIN_POSITIVE, 3.0, 7.0, 10.0, 20.0, 33.5, 60.0, 1000.0];

#[test]
fn wrap_lines_match_an_independent_model_on_random_paragraphs() {
    let mut rng = Rng(0x5EED_A4EA);
    for case in 0..3000 {
        let text = random_para(&mut rng, 24);
        let stops = stops_of(&text);
        let wrap = rng.pick(&[Wrap::None, Wrap::Word, Wrap::Anywhere]);
        let width = Some(rng.pick(WIDTHS));
        let got = wrap_lines(&text, &stops, wrap, width);
        let want = model_wrap(&text, stops.bytes(), wrap, width);
        assert_eq!(got, want, "case {case}: {text:?} {wrap:?} {width:?}");
    }
}

#[test]
fn wrap_lines_start_on_grapheme_boundaries_and_fit_unless_one_grapheme_overflows() {
    let mut rng = Rng(42);
    for _ in 0..2000 {
        let text = random_para(&mut rng, 30);
        let stops = stops_of(&text);
        let w = rng.pick(WIDTHS);
        for wrap in [Wrap::Word, Wrap::Anywhere] {
            let starts = wrap_lines(&text, &stops, wrap, Some(w));
            assert_eq!(starts[0], 0);
            assert!(starts.windows(2).all(|p| p[0] < p[1]), "{starts:?}");
            assert!(starts.iter().all(|b| stops.bytes().contains(b)));
            assert!(
                starts[1..].iter().all(|&b| b < text.len()),
                "dòng rỗng: {starts:?}"
            );
            let mut ends: Vec<usize> = starts[1..].to_vec();
            ends.push(text.len());
            for (s, e) in starts.iter().zip(ends) {
                let line = &text[*s..e];
                let content = line.trim_end_matches([' ', '\u{3000}', '\u{200b}']);
                let width = model_x(&text, s + content.len()) - model_x(&text, *s);
                let one = grapheme_boundaries(line).len() <= 2;
                let measured = if wrap == Wrap::Word {
                    width
                } else {
                    model_x(&text, e) - model_x(&text, *s)
                };
                assert!(measured <= w || one, "{text:?} {wrap:?} {w}: {line:?}");
            }
        }
    }
}

/// ui#67: đoạn có tab: chỗ ngắt và hoành độ trên mỗi dòng mềm bằng số đo của **chính dòng đó** vẽ riêng (mốc tab tính từ
/// đầu dòng), so với mô hình vét cạn; gồm đoạn dài hơn khúc đo đầu tiên của một dòng.
#[test]
fn tabbed_paragraphs_wrap_and_place_the_caret_by_each_line_alone() {
    let units = [
        "a",
        "W",
        " ",
        "\t",
        "\t",
        "e\u{301}",
        "👩\u{200d}💻",
        "\u{a0}",
    ];
    let mut rng = Rng(0x7AB);
    for case in 0..1500 {
        let n = rng.below(if case % 10 == 0 { 300 } else { 30 });
        let text: String = (0..n).map(|_| rng.pick(&units)).collect();
        let wrap = rng.pick(&[Wrap::None, Wrap::Word, Wrap::Anywhere]);
        let width = rng.pick(WIDTHS);
        let key = LayoutKey {
            style: style(),
            generation: 0,
            wrap,
            width: Some(width.to_bits()),
        };
        let layout = ParaLayout::measure(&mut Widths, &text, &key);
        let bounds = grapheme_boundaries(&text);
        let ctx = format!("case {case}: {text:?} {wrap:?} {width}");
        assert_eq!(
            layout.starts,
            model_wrap(&text, &bounds, wrap, Some(width)),
            "{ctx}"
        );
        for k in 0..layout.lines() {
            let r = layout.line_range(k);
            for &b in bounds.iter().filter(|b| r.start <= **b && **b <= r.end) {
                assert_eq!(
                    layout.x_on(k, b),
                    model_x(&text[r.clone()], b - r.start),
                    "{ctx}: dòng {k} byte {b}"
                );
            }
        }
    }
}

#[test]
fn wrap_lines_keep_one_line_for_unusable_widths() {
    let text = "xin chào thế giới 👩\u{200d}💻";
    let stops = stops_of(text);
    for wrap in [Wrap::None, Wrap::Word, Wrap::Anywhere] {
        for w in [
            None,
            Some(f32::NAN),
            Some(0.0),
            Some(-0.0),
            Some(-5.0),
            Some(f32::INFINITY),
            Some(f32::NEG_INFINITY),
        ] {
            assert_eq!(wrap_lines(text, &stops, wrap, w), vec![0], "{wrap:?} {w:?}");
        }
    }
    // Chuỗi rỗng: một dòng với mọi bề rộng.
    let empty = stops_of("");
    assert_eq!(wrap_lines("", &empty, Wrap::Anywhere, Some(1.0)), vec![0]);
}

#[test]
fn word_wrap_breaks_after_spaces_hangs_trailing_spaces_and_keeps_nbsp() {
    let wrap = |t: &str, w: f32| wrap_lines(t, &stops_of(t), Wrap::Word, Some(w));
    // "aaa " rộng 25, "aaa bbb" rộng 46: ngắt sau dấu cách.
    assert_eq!(wrap("aaa bbb", 28.0), vec![0, 4]);
    // Khoảng trắng treo không làm ngắt.
    assert_eq!(wrap("aaa      ", 21.0), vec![0]);
    // U+00A0 không phải cơ hội ngắt: từ quá dài thì cắt ở grapheme.
    assert_eq!(wrap("aa\u{a0}bb", 21.0), vec![0, 4]);
    // U+200B là cơ hội ngắt rộng 0.
    assert_eq!(wrap("aaa\u{200b}bbb", 28.0), vec![0, 6]);
    // Grapheme ghép (ZWJ, dấu tổ hợp) không bao giờ bị cắt, kể cả khi một mình nó quá rộng.
    let emoji = "👩\u{200d}💻👩\u{200d}💻";
    assert_eq!(wrap(emoji, 5.0), vec![0, "👩\u{200d}💻".len()]);
    assert_eq!(
        wrap_lines(
            "e\u{301}e\u{301}",
            &stops_of("e\u{301}e\u{301}"),
            Wrap::Anywhere,
            Some(1.0)
        ),
        vec![0, 3]
    );
    // Wrap::None: một dòng dù quá rộng.
    assert_eq!(
        wrap_lines("aaa bbb", &stops_of("aaa bbb"), Wrap::None, Some(7.0)),
        vec![0]
    );
}

#[test]
fn para_layout_places_soft_break_boundaries_on_both_lines() {
    let text = "aaa bbb ccc";
    let layout = ParaLayout::new(stops_of(text), text, Wrap::Word, Some(28.0));
    assert_eq!(layout.starts, vec![0, 4, 8]);
    assert_eq!(layout.lines(), 3);
    assert_eq!(layout.line_range(0), 0..4);
    assert_eq!(layout.line_range(2), 8..11);
    // Byte 4 là chỗ ngắt mềm: dòng dưới, hay dòng trên khi upstream.
    assert_eq!(layout.line_of(4, false), 1);
    assert_eq!(layout.line_of(4, true), 0);
    assert_eq!(layout.line_of(0, true), 0);
    let at4: Vec<_> = layout.positions(4).collect();
    assert_eq!(at4, vec![(0, 25.0, true), (1, 0.0, false)]);
    assert_eq!(
        layout.positions(5).collect::<Vec<_>>(),
        vec![(1, 7.0, false)]
    );
    assert_eq!(layout.x_on(2, 11), 21.0);
    // floor/ceil theo ranh giới grapheme của bảng.
    let t2 = "ae\u{301}b";
    let l2 = ParaLayout::new(stops_of(t2), t2, Wrap::None, None);
    assert_eq!(l2.floor(2), 1);
    assert_eq!(l2.ceil(2), 4);
    assert_eq!(l2.ceil(99), 5);
}

#[test]
fn split_paras_cover_every_line_feed() {
    assert_eq!(split_paras(""), vec![(0, 0)]);
    assert_eq!(split_paras("\n"), vec![(0, 0), (1, 0)]);
    assert_eq!(split_paras("ab\n\ncd"), vec![(0, 2), (3, 0), (4, 2)]);
    let mut rng = Rng(7);
    for _ in 0..500 {
        let n = rng.below(12);
        let text: String = (0..n).map(|_| rng.pick(&["a", "\n", "ệ"])).collect();
        let paras = split_paras(&text);
        assert_eq!(paras.len(), text.matches('\n').count() + 1);
        let rebuilt: Vec<&str> = paras.iter().map(|&(s, l)| &text[s..s + l]).collect();
        assert_eq!(rebuilt.join("\n"), text);
    }
}

#[test]
fn area_caret_goal_and_side_hold_only_for_the_recorded_caret() {
    let caret = AreaCaret {
        at: 5,
        goal_x: Some(30.0),
        upstream: true,
        revealed: None,
    };
    assert_eq!(caret.goal(5), Some(30.0));
    assert!(caret.upstream(5));
    // Con trỏ đổi qua đường khác: cột mong muốn và phía hết hiệu lực.
    assert_eq!(caret.goal(6), None);
    assert!(!caret.upstream(4));
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let c = AreaCaret {
            goal_x: Some(bad),
            ..caret
        };
        assert_eq!(c.goal(5), None);
    }
    assert_eq!(AreaCaret::default().goal(0), None);
}

#[test]
fn preedit_targets_keep_bytes_monotonic_and_ends_on_the_replaced_range() {
    let mut rng = Rng(0xFEED);
    for case in 0..1500 {
        let committed = random_para(&mut rng, 12);
        let bounds = grapheme_boundaries(&committed);
        let a = rng.pick(&bounds);
        let b = rng.pick(&bounds);
        let replaced = a.min(b)..a.max(b);
        let preedit = rng.pick(&["x", "a\u{301}", "nhữ", "日本"]);
        let shown = format!(
            "{}{}{}",
            &committed[..replaced.start],
            preedit,
            &committed[replaced.end..]
        );
        let layout = ParaLayout::new(stops_of(&shown), &shown, Wrap::Anywhere, Some(20.0));
        let span = PreeditSpan {
            shown: replaced.start..replaced.start + preedit.len(),
            replaced: replaced.clone(),
        };
        let t = preedit_targets(&layout, 0, &shown, &span, &committed[replaced.clone()]);
        let bytes: Vec<usize> = t.targets.iter().map(|t| t.byte).collect();
        assert!(
            bytes.windows(2).all(|p| p[0] <= p[1]),
            "case {case}: {bytes:?}"
        );
        assert_eq!(t.targets[t.ends.0].byte, replaced.start);
        assert_eq!(t.targets[t.ends.1].byte, replaced.end);
        // Mọi đích là ranh giới grapheme của chuỗi đã chốt.
        assert!(bytes.iter().all(|b| committed.is_char_boundary(*b)));
        // Đích theo thứ tự dòng rồi hoành độ.
        assert!(
            t.targets
                .windows(2)
                .all(|p| (p[0].line, p[0].x) <= (p[1].line, p[1].x)),
            "case {case}: {committed:?} {replaced:?} {preedit:?} {:?} {:?}",
            layout.starts,
            t.targets
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Số đoạn được đo / ngắt lại (bộ đếm của luồng test)
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Msg {
    Change(String),
}

struct Doc {
    value: String,
}

impl Ui for Doc {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        let Msg::Change(s) = msg;
        self.value = s;
    }

    fn view(&self) -> Element<Msg> {
        Element::column(vec![
            Element::text_area(TextArea::new(self.value.clone(), Msg::Change).rows(3, 8))
                .with_key("doc")
                .width(Length::Fixed(200.0)),
        ])
        .with_key("main")
    }
}

fn counts() -> (usize, usize) {
    (
        PARA_MEASURES.with(|n| n.get()),
        PARA_WRAPS.with(|n| n.get()),
    )
}

// Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
#[allow(clippy::field_reassign_with_default)]
#[test]
fn typing_a_character_measures_and_wraps_exactly_one_paragraph() {
    let doc: String = (0..200)
        .map(|i| format!("đoạn {i} có vài từ để ngắt dòng mềm trong ô hẹp"))
        .collect::<Vec<_>>()
        .join("\n");
    let mut h = Harness::builder(Doc { value: doc }, Size::new(400.0, 300.0))
        .caret_metrics(Widths)
        .start();
    h.key(NamedKey::Tab);
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["doc"])));
    // Ctrl+Home: sửa đoạn đầu (các đoạn sau là hậu tố dùng lại).
    let mut ctrl = Modifiers::default();
    ctrl.ctrl = true;
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.send(PlatformEvent::key(
            Key::Named(NamedKey::Home),
            state,
            false,
            ctrl,
        ));
    }
    for c in ["x", "ệ", " ", "y"] {
        let before = counts();
        let key = Key::Character(c.to_owned());
        h.send(
            PlatformEvent::key(
                key.clone(),
                ButtonState::Pressed,
                false,
                Modifiers::default(),
            )
            .with_text(c.to_owned()),
        );
        h.send(PlatformEvent::TextInput(c.to_owned()));
        h.send(PlatformEvent::key(
            key,
            ButtonState::Released,
            false,
            Modifiers::default(),
        ));
        let after = counts();
        assert_eq!(
            (after.0 - before.0, after.1 - before.1),
            (1, 1),
            "gõ {c:?}: số đoạn được đo, được ngắt lại"
        );
    }
    assert!(h.app().value.starts_with("xệ y"));
}

/// Bản đo cho mỗi lần đo một bề rộng ký tự khác (3 tới 15 dp): cùng một đoạn đo hai lần ra hai số dòng mềm khác nhau, nên
/// không phép tính nào của khung dựa được vào chuyện hai lần đo trùng nhau.
struct Shifting(u32);

impl CaretMetrics for Shifting {
    fn caret_positions(&mut self, text: &str, _style: &TextStyle, stops: &[usize]) -> Vec<f32> {
        self.0 = self.0.wrapping_add(1);
        let k = 3.0 + (self.0 % 7) as f32 * 2.0;
        stops
            .iter()
            .map(|&b| text[..b].chars().count() as f32 * k)
            .collect()
    }
}

/// Khung đã chốt của ô thử là **một thế hệ**: bảng dòng, tổng, độ lệch cuộn tối đa, các dòng đã vẽ và hộp con trỏ đều
/// suy từ chính bảng đoạn của khung; `revealed`: lần thao tác vừa rồi đổi con trỏ hay chuỗi, nên con trỏ phải nằm trong
/// vùng nhìn.
fn assert_one_generation(h: &Harness<Doc>, revealed: bool, ctx: &dyn Fn() -> String) {
    let frames: Vec<_> = h.ui_app().area_frames().iter().collect();
    assert_eq!(frames.len(), 1, "một khung\n{}", ctx());
    let (id, f) = frames[0];
    assert_eq!(f.first_line.len(), f.paras.len() + 1, "{}", ctx());
    assert_eq!(f.first_line[0], 0, "{}", ctx());
    for (i, p) in f.paras.iter().enumerate() {
        assert_eq!(
            f.first_line[i + 1] - f.first_line[i],
            p.lines(),
            "bảng dòng của đoạn {i} không cùng thế hệ với bố cục của nó\n{}",
            ctx()
        );
    }
    let total = f.total_lines();
    let view_h = f.clip.size.height;
    assert_eq!(
        f.max_scroll_y,
        (total as f32 * f.line_h - view_h).max(0.0),
        "{}",
        ctx()
    );
    assert!(
        (0.0..=f.max_scroll_y).contains(&f.scroll_y),
        "độ lệch {} ngoài [0, {}]\n{}",
        f.scroll_y,
        f.max_scroll_y,
        ctx()
    );
    // Dòng đã vẽ: đúng các dòng của vùng nhìn ± đệm (theo độ lệch của khung) mà đoạn đã đo, theo thứ tự, mỗi dòng đúng
    // vùng byte của bảng.
    let lo = ((f.scroll_y / f.line_h).floor() as usize).saturating_sub(PAD_LINES);
    let hi = (((f.scroll_y + view_h) / f.line_h).ceil() as usize + PAD_LINES).min(total);
    let want: Vec<(usize, Range<usize>)> = (lo..hi.max(lo))
        .filter_map(|line| f.line_bounds(line).map(|(s, e, _)| (line, s..e)))
        .collect();
    let got: Vec<(usize, Range<usize>)> = f
        .painted
        .iter()
        .map(|p| (p.line, p.range.clone()))
        .collect();
    assert_eq!(got, want, "dòng đã vẽ\n{}", ctx());
    let edit = h
        .ui_app()
        .runtime()
        .state(id)
        .and_then(|s| s.edit.clone())
        .expect("state soạn thảo");
    let caret = f.caret.expect("ô đang focus có hộp con trỏ");
    let c = edit.caret();
    let lines = [f.locate(c, false).0, f.locate(c, true).0];
    assert!(
        lines.iter().any(|&k| f.line_y(k) == caret.origin.y),
        "hộp con trỏ y={} không ở dòng {lines:?} của bảng\n{}",
        caret.origin.y,
        ctx()
    );
    if revealed {
        let (top, bottom) = (f.clip.origin.y, f.clip.origin.y + view_h);
        assert!(
            caret.origin.y >= top - 1.0 && caret.origin.y + caret.size.height <= bottom + 1.0,
            "con trỏ {caret:?} ngoài vùng nhìn {top}..{bottom}\n{}",
            ctx()
        );
    }
}

#[allow(clippy::field_reassign_with_default)]
fn chord(h: &mut Harness<Doc>, k: NamedKey, ctrl: bool) {
    let mut m = Modifiers::default();
    m.ctrl = ctrl;
    for state in [ButtonState::Pressed, ButtonState::Released] {
        h.send(PlatformEvent::key(Key::Named(k), state, false, m));
    }
}

/// Phiên ngẫu nhiên trên tài liệu nhiều đoạn với bản đo [`Shifting`]; sau mỗi thao tác khung đã chốt là một thế hệ.
/// Trả số khung đã dừng ở trần vòng đo.
fn random_generation_sessions(cap: usize, seeds: Range<u64>) -> usize {
    const UNITS: &[&str] = &["a", "b", "W", " ", "ệ", "e\u{301}", "👩\u{200d}💻"];
    ROUND_CAP.with(|c| c.set(cap));
    ROUND_CAP_HITS.with(|n| n.set(0));
    for seed in seeds {
        let mut rng = Rng(0x5E7_0000 + seed);
        let n = 20 + rng.below(100);
        let doc: Vec<String> = (0..n)
            .map(|_| {
                (0..rng.below(80))
                    .map(|_| rng.pick(UNITS))
                    .collect::<String>()
            })
            .collect();
        let mut h = Harness::builder(
            Doc {
                value: doc.join("\n"),
            },
            Size::new(400.0, 300.0),
        )
        .caret_metrics(Shifting(seed as u32))
        .start();
        h.key(NamedKey::Tab);
        let id = WidgetId::from_keys(["doc"]);
        assert_eq!(h.focused(), Some(id.clone()));
        let mut log = vec![format!("cap {cap} seed {seed} paragraphs {n}")];
        let now = |h: &Harness<Doc>| {
            h.ui_app()
                .runtime()
                .state(&id)
                .and_then(|s| s.edit.as_ref())
                .map(|e| (e.caret(), e.text().to_owned()))
        };
        assert_one_generation(&h, true, &|| log.join("\n"));
        for _ in 0..40 {
            let before = now(&h);
            let r = h.rect_of(&id).expect("ô");
            let keys = [
                (NamedKey::Home, true),
                (NamedKey::End, true),
                (NamedKey::PageUp, false),
                (NamedKey::PageDown, false),
                (NamedKey::ArrowUp, false),
                (NamedKey::ArrowDown, false),
                (NamedKey::Enter, false),
            ];
            match rng.below(10) {
                i @ 0..=6 => {
                    let (k, ctrl) = keys[i];
                    log.push(format!("key {k:?} ctrl={ctrl}"));
                    chord(&mut h, k, ctrl);
                }
                7 => {
                    let u = rng.pick(UNITS);
                    log.push(format!("type {u:?}"));
                    h.type_text(u);
                }
                8 => {
                    let lines = rng.below(40) as f32 - 20.0;
                    log.push(format!("wheel {lines}"));
                    let mid = Point::new(
                        r.origin.x + r.size.width / 2.0,
                        r.origin.y + r.size.height / 2.0,
                    );
                    h.scroll_at(mid, lines);
                }
                _ => {
                    let x = r.origin.x + rng.below(r.size.width as usize) as f32;
                    let y = r.origin.y + rng.below(r.size.height as usize) as f32;
                    log.push(format!("press {x} {y}"));
                    h.click_at(Point::new(x, y));
                }
            }
            let revealed = now(&h) != before;
            assert_one_generation(&h, revealed, &|| log.join("\n"));
        }
    }
    ROUND_CAP.with(|c| c.set(MAX_ROUNDS));
    ROUND_CAP_HITS.with(std::cell::Cell::get)
}

#[test]
fn a_frame_stopped_at_the_round_cap_is_one_generation() {
    // Trần 0: dừng trước mọi vòng đo, khi vùng nhìn còn đoạn chưa đo (nhánh trần thật sự chạy). Trần 1..3: dừng ngay sau
    // vòng đo làm các đoạn đổi chiều cao; khung vẫn phải suy mọi thứ từ bảng đoạn hiện tại (bắt bản "dùng hình học tính
    // trước lần đo cuối").
    assert!(
        random_generation_sessions(0, 0..12) > 0,
        "trần 0: phiên thử phải chạm nhánh trần"
    );
    for cap in [1, 2, 3] {
        random_generation_sessions(cap, 0..12);
    }
    // Trần thật: phiên thử không chạm trần (vòng đo hội tụ).
    assert_eq!(random_generation_sessions(MAX_ROUNDS, 0..12), 0);
}
