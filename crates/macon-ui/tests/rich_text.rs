//! Test của `RichText` (ui#156): đoạn nhiều kiểu xuống dòng như một dòng chữ, chọn bằng chuột, chép bằng phím, menu ngữ cảnh.
//! Thuần CPU. Bản đo giả: mọi ký tự rộng 0,5 em.

use std::time::Duration;

use macon_ui::app::UiCx;
use macon_ui::components::{Element, SurfaceRole, TextRole};
use macon_ui::engine::display_list::{DisplayList, Primitive, RectPrimitive, TextPrimitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, CursorIcon, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::engine::text::{FontStyle, FontWeight};
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Align, Length};
use macon_ui::runtime::Ui;
use macon_ui::testing::{Harness, audit_targets};
use macon_ui::themes::{ColorRole, Theme};
use macon_ui::widgets::menu::{Menu, MenuItem};
use macon_ui::widgets::popup::Anchor;
use macon_ui::widgets::rich_text::{RichText, TextRun};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 400.0,
};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Menu(Point),
    Close,
    Copy,
    SelectAll,
    Press,
}

type El = Element<Msg>;

struct Demo {
    first: RichText,
    second: RichText,
    /// Bề rộng của hai đoạn, tính bằng ký tự.
    cols: f32,
    /// Áp lên đoạn đầu.
    with: fn(El) -> El,
    menu: Option<Point>,
}

impl Ui for Demo {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Menu(at) => self.menu = Some(at),
            Msg::Close => self.menu = None,
            Msg::Copy => {
                self.menu = None;
                if let Some(text) = cx.selected_text(&first()) {
                    cx.set_clipboard_text(text).expect("clipboard");
                }
            }
            Msg::SelectAll => {
                self.menu = None;
                assert!(cx.select_all_text(&first()));
            }
            Msg::Press => {}
        }
    }

    fn view(&self) -> El {
        let width = Length::Fixed(self.cols * advance());
        let page = Element::column(vec![
            (self.with)(Element::rich_text(self.first.clone()))
                .width(width)
                .on_context_menu(Msg::Menu)
                .with_key("first"),
            Element::rich_text(self.second.clone())
                .width(width)
                .with_key("second"),
            Element::button("b", Msg::Press).with_key("button"),
        ])
        .align(Align::Start)
        .fill()
        .with_key("page");
        let mut layers = vec![page];
        if let Some(at) = self.menu {
            let menu = Menu::new(Anchor::Point(at), Msg::Close)
                .item(MenuItem::new("copy", "Copy", Msg::Copy))
                .item(MenuItem::new("all", "Select all", Msg::SelectAll));
            layers.push(Element::menu(menu).with_key("menu"));
        }
        Element::stack(layers)
    }
}

fn size() -> f32 {
    Theme::light().typography.body
}

fn advance() -> f32 {
    size() * 0.5
}

fn line() -> f32 {
    size() * 1.25
}

fn first() -> WidgetId {
    WidgetId::from_keys(["page", "first"])
}

fn second() -> WidgetId {
    WidgetId::from_keys(["page", "second"])
}

fn demo<T: Into<TextRun>>(runs: impl IntoIterator<Item = T>, cols: f32) -> Demo {
    Demo {
        first: RichText::new(runs),
        second: RichText::new(["other words"]),
        cols,
        with: |el| el,
        menu: None,
    }
}

fn start(demo: Demo) -> Harness<Demo> {
    Harness::new(demo, VIEWPORT)
}

fn plain(text: &str) -> Harness<Demo> {
    start(demo([text], 40.0))
}

/// `plain **bold** and `code``.
fn mixed() -> [TextRun; 4] {
    [
        TextRun::new("plain "),
        TextRun::new("bold").bold(),
        TextRun::new(" and "),
        TextRun::new("code").code(),
    ]
}

fn rect(h: &Harness<Demo>, id: &WidgetId) -> Rect {
    h.rect_of(id).expect("widget có trong layout")
}

/// Điểm ở cột `col` (tính bằng ký tự) của dòng `row` của `id`.
fn at_of(h: &Harness<Demo>, id: &WidgetId, row: usize, col: f32) -> Point {
    let r = rect(h, id);
    Point::new(
        r.origin.x + col * advance(),
        r.origin.y + (row as f32 + 0.5) * line(),
    )
}

fn at(h: &Harness<Demo>, row: usize, col: f32) -> Point {
    at_of(h, &first(), row, col)
}

fn button(h: &mut Harness<Demo>, button: PointerButton, state: ButtonState, position: Point) {
    h.send(PlatformEvent::PointerButton {
        button,
        state,
        position,
    });
}

fn down(h: &mut Harness<Demo>, p: Point) {
    h.hover(p);
    button(h, PointerButton::Primary, ButtonState::Pressed, p);
}

fn up(h: &mut Harness<Demo>, p: Point) {
    button(h, PointerButton::Primary, ButtonState::Released, p);
}

fn drag(h: &mut Harness<Demo>, from: Point, to: Point) {
    down(h, from);
    h.hover(to);
    up(h, to);
}

#[allow(clippy::field_reassign_with_default)]
fn shift(h: &mut Harness<Demo>, on: bool) {
    let mut modifiers = Modifiers::default();
    modifiers.shift = on;
    h.send(PlatformEvent::ModifiersChanged(modifiers));
}

/// Chữ mà Ctrl+C chép được; `None` nếu clipboard không đổi.
fn copied(h: &mut Harness<Demo>) -> Option<String> {
    h.put_clipboard("(cũ)");
    h.press("Ctrl+C");
    let text = h.host().clipboard().expect("clipboard").to_owned();
    (text != "(cũ)").then_some(text)
}

fn primitives(list: &DisplayList, out: &mut Vec<Primitive>) {
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => primitives(group.content(), out),
            other => out.push(other.clone()),
        }
    }
}

fn drawn(h: &mut Harness<Demo>) -> (Vec<RectPrimitive>, Vec<TextPrimitive>) {
    let mut all = Vec::new();
    primitives(h.render(), &mut all);
    let (mut rects, mut texts) = (Vec::new(), Vec::new());
    for p in all {
        match p {
            Primitive::Rect(r) => rects.push(r),
            Primitive::Text(t) => texts.push(t),
            _ => {}
        }
    }
    (rects, texts)
}

/// Các mảnh chữ của đoạn đầu: (dòng, cột, chữ).
fn pieces(h: &mut Harness<Demo>) -> Vec<(usize, usize, String)> {
    let r = rect(h, &first());
    let (_, texts) = drawn(h);
    texts
        .into_iter()
        .filter(|t| t.origin.y + 0.1 < r.origin.y + r.size.height && t.origin.y >= r.origin.y - 0.1)
        .map(|t| {
            (
                ((t.origin.y - r.origin.y) / line()).round() as usize,
                ((t.origin.x - r.origin.x) / advance()).round() as usize,
                t.text,
            )
        })
        .collect()
}

/// Vùng chọn đã vẽ trên đoạn đầu: (dòng, cột đầu, cột cuối), làm tròn.
fn marks(h: &mut Harness<Demo>) -> Vec<(usize, usize, usize)> {
    let r = rect(h, &first());
    let selection = Theme::light().colors.selection;
    let (rects, _) = drawn(h);
    rects
        .into_iter()
        .filter(|p| p.fill == selection)
        .map(|p| {
            let x = p.rect.origin.x - r.origin.x;
            (
                ((p.rect.origin.y - r.origin.y) / line()).round() as usize,
                (x / advance()).round() as usize,
                ((x + p.rect.size.width) / advance()).round() as usize,
            )
        })
        .collect()
}

fn owned(rows: &[(usize, usize, &str)]) -> Vec<(usize, usize, String)> {
    rows.iter()
        .map(|&(row, col, text)| (row, col, text.to_owned()))
        .collect()
}

// ---- Dàn và vẽ ----

#[test]
fn runs_of_different_styles_share_one_line() {
    let mut h = start(demo(mixed(), 40.0));
    let expected = owned(&[
        (0, 0, "plain "),
        (0, 6, "bold"),
        (0, 10, " and "),
        (0, 15, "code"),
    ]);
    assert_eq!(pieces(&mut h), expected);
}

#[test]
fn each_run_is_drawn_in_its_own_style_at_one_size() {
    let mut h = start(demo(
        [
            TextRun::new("a"),
            TextRun::new("b").bold(),
            TextRun::new("c").italic(),
            TextRun::new("d").code(),
            TextRun::new("e")
                .weight(FontWeight::MEDIUM)
                .color(ColorRole::Error),
        ],
        40.0,
    ));
    let theme = Theme::light();
    let (_, texts) = drawn(&mut h);
    let of = |text: &str| texts.iter().find(|t| t.text == text).expect("mảnh chữ");
    assert_eq!(of("a").style, theme.typography.style_for(TextRole::Body));
    assert_eq!(of("a").color, theme.colors.on_background);
    assert_eq!(of("b").style.weight, FontWeight::BOLD);
    assert_eq!(of("c").style.style, FontStyle::Italic);
    assert_eq!(of("d").style.family, theme.typography.mono);
    assert_eq!(of("e").style.weight, FontWeight::MEDIUM);
    assert_eq!(of("e").color, theme.colors.error);
    assert!(
        ["a", "b", "c", "d", "e"]
            .iter()
            .all(|t| of(t).style.size == size())
    );
}

#[test]
fn the_runs_wrap_as_one_paragraph() {
    // "plain bold and code" trong 10 cột: khoảng trắng treo ở cuối dòng.
    let mut h = start(demo(mixed(), 10.0));
    let expected = owned(&[
        (0, 0, "plain "),
        (0, 6, "bold"),
        (0, 10, " "),
        (1, 0, "and "),
        (1, 4, "code"),
    ]);
    assert_eq!(pieces(&mut h), expected);
    assert_eq!(rect(&h, &first()).size.height, 2.0 * line());
}

#[test]
fn a_style_change_inside_a_word_is_not_a_place_to_wrap() {
    let runs = [
        TextRun::new("one tw"),
        TextRun::new("oth").bold(),
        TextRun::new("ree"),
    ];
    let mut h = start(demo(runs, 8.0));
    let expected = owned(&[(0, 0, "one "), (1, 0, "tw"), (1, 2, "oth"), (1, 5, "ree")]);
    assert_eq!(pieces(&mut h), expected);
}

#[test]
fn a_line_break_starts_a_line_and_an_empty_line_keeps_its_height() {
    let mut h = plain("ab\n\ncd");
    assert_eq!(pieces(&mut h), owned(&[(0, 0, "ab"), (2, 0, "cd")]));
    // Layout đưa mép hộp về điểm ảnh nguyên.
    assert_eq!(rect(&h, &first()).size.height, (3.0 * line()).round());
}

#[test]
fn a_run_that_starts_with_a_combining_mark_does_not_split_the_letter() {
    let mut h = start(demo(
        [TextRun::new("e"), TextRun::new("\u{301}x").bold()],
        40.0,
    ));
    assert_eq!(
        pieces(&mut h).into_iter().map(|p| p.2).collect::<Vec<_>>(),
        ["e\u{301}", "x"]
    );
}

#[test]
fn a_tab_leaves_a_gap_and_is_not_drawn() {
    let mut h = plain("a\tb");
    let drawn = pieces(&mut h);
    assert_eq!(drawn.len(), 2);
    assert_eq!((drawn[0].2.as_str(), drawn[1].2.as_str()), ("a", "b"));
    assert!(drawn[1].1 > 1, "{drawn:?}");
}

#[test]
fn an_empty_text_takes_one_line_and_no_input() {
    let h = plain("");
    assert_eq!(rect(&h, &first()).size.height, line().round());
    assert!(!h.interactive_ids().contains(&first()));
}

#[test]
fn a_fractional_scale_keeps_the_lines_and_the_hit_test() {
    let mut h = Harness::builder(demo(mixed(), 10.0), VIEWPORT)
        .scale(1.25)
        .start();
    assert_eq!(pieces(&mut h).len(), 5);
    let (from, to) = (at(&h, 0, 6.1), at(&h, 1, 3.1));
    drag(&mut h, from, to);
    assert_eq!(copied(&mut h).as_deref(), Some("bold and"));
}

// ---- Chuột ----

#[test]
fn dragging_selects_across_runs() {
    let mut h = start(demo(mixed(), 40.0));
    let (from, to) = (at(&h, 0, 3.1), at(&h, 0, 16.9));
    drag(&mut h, from, to);
    assert_eq!(marks(&mut h), [(0, 3, 17)]);
    assert_eq!(copied(&mut h).as_deref(), Some("in bold and co"));
}

#[test]
fn dragging_backwards_selects_the_same_text() {
    let mut h = start(demo(mixed(), 40.0));
    let (from, to) = (at(&h, 0, 16.9), at(&h, 0, 3.1));
    drag(&mut h, from, to);
    assert_eq!(copied(&mut h).as_deref(), Some("in bold and co"));
}

#[test]
fn a_selection_over_wrapped_lines_copies_no_line_break() {
    let mut h = start(demo(mixed(), 10.0));
    let (from, to) = (at(&h, 0, 6.0), at(&h, 1, 8.0));
    drag(&mut h, from, to);
    assert_eq!(copied(&mut h).as_deref(), Some("bold and code"));
    let marks = marks(&mut h);
    assert_eq!((marks[0].0, marks[0].1), (0, 6));
    assert_eq!(marks[1], (1, 0, 8));
}

#[test]
fn a_selection_over_a_line_break_copies_it() {
    let mut h = plain("ab\ncd");
    let (from, to) = (at(&h, 0, 1.0), at(&h, 1, 1.0));
    drag(&mut h, from, to);
    assert_eq!(copied(&mut h).as_deref(), Some("b\nc"));
}

#[test]
fn dragging_out_of_the_element_stops_at_its_ends() {
    let mut h = plain("ab\ncd");
    let from = at(&h, 0, 1.0);
    down(&mut h, from);
    h.hover(Point::new(390.0, 390.0));
    assert_eq!(copied(&mut h).as_deref(), Some("b\ncd"));
    h.hover(Point::new(-50.0, -50.0));
    assert_eq!(copied(&mut h).as_deref(), Some("a"));
}

#[test]
fn the_pointer_moving_after_the_release_selects_nothing_more() {
    let mut h = plain("abcdef");
    let (from, to, later) = (at(&h, 0, 0.0), at(&h, 0, 2.0), at(&h, 0, 5.0));
    drag(&mut h, from, to);
    h.hover(later);
    assert_eq!(copied(&mut h).as_deref(), Some("ab"));
}

#[test]
fn a_click_clears_the_selection() {
    let mut h = plain("abcdef");
    let (from, to) = (at(&h, 0, 0.0), at(&h, 0, 3.0));
    drag(&mut h, from, to);
    assert_eq!(marks(&mut h).len(), 1);
    h.advance(Duration::from_secs(1));
    h.click_at(to);
    assert_eq!(copied(&mut h), None);
    assert_eq!(marks(&mut h), []);
}

#[test]
fn a_double_click_selects_the_word_across_a_style_change() {
    let runs = [
        TextRun::new("one tw"),
        TextRun::new("oth").bold(),
        TextRun::new("ree four"),
    ];
    let mut h = start(demo(runs, 40.0));
    let p = at(&h, 0, 5.5);
    h.click_at(p).click_at(p);
    assert_eq!(copied(&mut h).as_deref(), Some("twothree"));
}

#[test]
fn a_double_click_drag_extends_by_words_both_ways() {
    let mut h = plain("one two three four");
    let p = at(&h, 0, 5.5);
    h.click_at(p);
    down(&mut h, p);
    let right = at(&h, 0, 9.2);
    h.hover(right);
    assert_eq!(copied(&mut h).as_deref(), Some("two three"));
    let left = at(&h, 0, 1.5);
    h.hover(left);
    assert_eq!(copied(&mut h).as_deref(), Some("one two"));
}

#[test]
fn a_word_drag_below_the_text_reaches_its_end() {
    let mut h = plain("one two\nthree four");
    let p = at(&h, 0, 0.5);
    h.click_at(p);
    down(&mut h, p);
    let below = at(&h, 9, 0.5);
    h.hover(below);
    assert_eq!(copied(&mut h).as_deref(), Some("one two\nthree four"));
}

#[test]
fn a_triple_click_selects_the_paragraph() {
    let mut h = start(demo(["one two three\nfour"], 8.0));
    let p = at(&h, 1, 1.5);
    h.click_at(p).click_at(p).click_at(p);
    assert_eq!(copied(&mut h).as_deref(), Some("one two three"));
}

#[test]
fn a_shift_click_extends_from_the_anchor() {
    let mut h = plain("abcdefgh");
    let (anchor, right, left) = (at(&h, 0, 3.0), at(&h, 0, 6.0), at(&h, 0, 1.0));
    h.click_at(anchor);
    shift(&mut h, true);
    h.click_at(right);
    shift(&mut h, false);
    assert_eq!(copied(&mut h).as_deref(), Some("def"));
    h.advance(Duration::from_secs(1));
    shift(&mut h, true);
    h.click_at(left);
    shift(&mut h, false);
    assert_eq!(copied(&mut h).as_deref(), Some("bc"));
}

#[test]
fn the_pointer_is_a_text_cursor_over_the_text() {
    let mut h = plain("abc");
    let p = at(&h, 0, 1.0);
    h.hover(p);
    assert_eq!(h.host().cursor(), CursorIcon::Text);
}

#[test]
fn losing_the_window_ends_the_drag_and_keeps_the_selection() {
    let mut h = plain("abcdef");
    let (from, mid, later) = (at(&h, 0, 0.0), at(&h, 0, 2.0), at(&h, 0, 5.0));
    down(&mut h, from);
    h.hover(mid);
    h.window_focus(false);
    h.window_focus(true);
    h.hover(later);
    assert_eq!(copied(&mut h).as_deref(), Some("ab"));
}

#[test]
fn only_one_element_has_a_selection() {
    let mut h = plain("abcdef");
    let (from, to) = (at(&h, 0, 0.0), at(&h, 0, 3.0));
    drag(&mut h, from, to);
    let (from, to) = (at_of(&h, &second(), 0, 0.0), at_of(&h, &second(), 0, 5.0));
    drag(&mut h, from, to);
    assert_eq!(copied(&mut h).as_deref(), Some("other"));
    assert_eq!(marks(&mut h).len(), 1);
}

// ---- Phím và focus ----

#[test]
fn a_click_focuses_the_text_and_tab_stops_at_it() {
    let mut h = plain("abc");
    h.click(&first());
    assert_eq!(h.focused(), Some(first()));
    h.press("Tab");
    assert_eq!(h.focused(), Some(second()));
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(first()));
}

#[test]
#[allow(clippy::field_reassign_with_default)]
fn ctrl_a_selects_everything_and_both_copy_keys_work() {
    let mut h = start(demo(mixed(), 10.0));
    h.press("Tab").press("Ctrl+A");
    assert_eq!(copied(&mut h).as_deref(), Some("plain bold and code"));
    h.put_clipboard("(cũ)");
    // `press` không đọc được tên phím `Insert`.
    let mut ctrl = Modifiers::default();
    ctrl.ctrl = true;
    let insert = Key::Named(NamedKey::Insert);
    h.send(PlatformEvent::key(
        insert,
        ButtonState::Pressed,
        false,
        ctrl,
    ));
    assert_eq!(h.host().clipboard(), Some("plain bold and code"));
}

#[test]
fn copying_without_a_selection_leaves_the_clipboard_alone() {
    let mut h = plain("abc");
    h.press("Tab");
    assert_eq!(h.focused(), Some(first()));
    assert_eq!(copied(&mut h), None);
}

#[test]
fn a_clipboard_that_fails_does_not_lose_the_selection() {
    let mut h = plain("abc");
    h.press("Tab")
        .press("Ctrl+A")
        .set_clipboard_available(false);
    h.press("Ctrl+C");
    assert_eq!(marks(&mut h).len(), 1);
}

#[test]
fn moving_the_focus_keeps_the_selection() {
    let mut h = plain("abc");
    h.press("Tab").press("Ctrl+A").press("Tab");
    assert_eq!(h.focused(), Some(second()));
    assert_eq!(marks(&mut h), [(0, 0, 3)]);
}

#[test]
fn a_text_out_of_the_tab_order_still_selects_with_the_mouse() {
    let mut h = start(Demo {
        with: |el| el.focusable(false),
        ..demo(["abcdef"], 40.0)
    });
    let (from, to) = (at(&h, 0, 1.0), at(&h, 0, 4.0));
    drag(&mut h, from, to);
    assert_eq!(h.focused(), None);
    assert_eq!(marks(&mut h), [(0, 1, 4)]);
    h.press("Tab");
    assert_eq!(h.focused(), Some(second()));
}

// ---- Menu ngữ cảnh ----

fn right_click(h: &mut Harness<Demo>, p: Point) {
    button(h, PointerButton::Secondary, ButtonState::Pressed, p);
    button(h, PointerButton::Secondary, ButtonState::Released, p);
}

#[test]
fn the_context_menu_keeps_the_selection_and_copies_it() {
    let mut h = start(demo(mixed(), 40.0));
    let (from, to) = (at(&h, 0, 6.0), at(&h, 0, 10.0));
    drag(&mut h, from, to);
    right_click(&mut h, to);
    assert!(h.app().menu.is_some());
    assert_eq!(marks(&mut h).first(), Some(&(0, 6, 10)));
    h.key(NamedKey::Enter);
    assert!(h.app().menu.is_none());
    assert_eq!(h.host().clipboard(), Some("bold"));
}

#[test]
fn the_context_menu_can_select_everything() {
    let mut h = start(demo(mixed(), 40.0));
    let p = at(&h, 0, 1.0);
    right_click(&mut h, p);
    h.key(NamedKey::ArrowDown).key(NamedKey::ArrowDown);
    h.key(NamedKey::Enter);
    assert!(h.app().menu.is_none());
    assert_eq!(marks(&mut h), [(0, 0, 19)]);
}

// ---- `view` đổi ----

#[test]
fn a_growing_reply_keeps_the_selection() {
    let mut h = plain("one two");
    let (from, to) = (at(&h, 0, 0.0), at(&h, 0, 3.0));
    drag(&mut h, from, to);
    h.app_mut().first = RichText::new([TextRun::new("one two "), TextRun::new("three").bold()]);
    h.post([Msg::Press]);
    assert_eq!(pieces(&mut h).len(), 2);
    assert_eq!(copied(&mut h).as_deref(), Some("one"));
}

#[test]
fn a_drag_goes_on_while_the_reply_grows() {
    let mut h = plain("one");
    let from = at(&h, 0, 0.0);
    down(&mut h, from);
    h.app_mut().first = RichText::new(["one two"]);
    h.post([Msg::Press]);
    let to = at(&h, 0, 7.0);
    h.hover(to);
    assert_eq!(copied(&mut h).as_deref(), Some("one two"));
}

#[test]
fn another_text_ends_the_drag() {
    let mut h = plain("abcdef");
    let (from, mid) = (at(&h, 0, 2.0), at(&h, 0, 4.0));
    down(&mut h, from);
    h.hover(mid);
    h.app_mut().first = RichText::new(["xyzuvw"]);
    h.post([Msg::Press]);
    let to = at(&h, 0, 5.0);
    h.hover(to);
    assert_eq!(copied(&mut h), None);
}

#[test]
fn another_text_clears_the_selection() {
    let mut h = plain("one two");
    h.press("Tab").press("Ctrl+A");
    assert_eq!(marks(&mut h).len(), 1);
    h.app_mut().first = RichText::new(["one six"]);
    h.post([Msg::Press]);
    assert_eq!(marks(&mut h), []);
    assert_eq!(copied(&mut h), None);
}

#[test]
fn a_new_width_wraps_again_and_keeps_the_selection() {
    let mut h = start(demo(mixed(), 40.0));
    h.press("Tab").press("Ctrl+A");
    h.app_mut().cols = 10.0;
    h.post([Msg::Press]);
    assert_eq!(marks(&mut h).len(), 2);
    assert_eq!(copied(&mut h).as_deref(), Some("plain bold and code"));
}

// ---- Trạng thái ----

fn inert(demo: Demo) {
    let mut h = start(demo);
    assert!(!h.interactive_ids().contains(&first()));
    let (from, to) = (at(&h, 0, 0.0), at(&h, 0, 3.0));
    drag(&mut h, from, to);
    assert_eq!((h.focused(), marks(&mut h)), (None, vec![]));
    assert_eq!(pieces(&mut h).len(), 1);
}

#[test]
fn a_text_that_is_not_selectable_is_a_label() {
    inert(Demo {
        first: RichText::new(["abcdef"]).selectable(false),
        ..demo([""], 40.0)
    });
}

#[test]
fn a_disabled_text_is_dimmed_and_takes_no_input() {
    let off = || Demo {
        with: |el| el.disabled(true),
        ..demo(["abcdef"], 40.0)
    };
    inert(off());
    let (_, texts) = drawn(&mut start(off()));
    assert!(texts[0].color.a < 1.0);
}

#[test]
fn the_selection_shows_on_a_primary_background() {
    let mut h = start(Demo {
        with: |el| el.surface(SurfaceRole::Primary),
        ..demo(["abc"], 40.0)
    });
    let (before, texts) = drawn(&mut h);
    assert_eq!(texts[0].color, Theme::light().colors.on_primary);
    h.press("Tab").press("Ctrl+A");
    let (after, _) = drawn(&mut h);
    let own = |rects: &[RectPrimitive]| {
        let width = 3.0 * advance();
        rects
            .iter()
            .filter(|r| (r.rect.size.width - width).abs() < 0.01)
            .count()
    };
    assert_eq!(own(&after), own(&before) + 1);
}

/// Chữ trong dòng văn bản không phải nút bấm: WCAG 2.5.8 miễn cỡ tối thiểu cho nó.
#[test]
fn a_single_line_of_text_passes_the_target_audit() {
    let h = plain("abc");
    let ids = h.interactive_ids();
    assert!(ids.contains(&first()));
    assert_eq!(audit_targets(h.ui_app(), &ids, 24.0), []);
}
