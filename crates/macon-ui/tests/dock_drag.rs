//! Test kéo thả tab của `Element::dock` (ui#96) và đường bàn phím tương ứng, qua API công khai.

use std::path::PathBuf;
use std::time::Duration;

use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key as InputKey, NamedKey, PointerButton, ScrollDelta};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::runtime::{EventFlow, KeyPress, Ui};
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{Harness, assert_golden, dump_display_list};
use macon_ui::widgets::dock::{
    Dock, DockAction, DockSide, DockSpec, DockTab, DockTarget, DockTree, GroupId, SplitAxis,
    dock_panel_key, dock_tabs_key,
};
use macon_ui::widgets::modal::Modal;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Dock(DockAction),
    Disable,
    OpenModal,
    Nothing,
}

struct App {
    tree: DockTree,
    sent: Vec<DockAction>,
    ignore: bool,
    disabled: bool,
    /// Mở modal trong nội dung các bảng.
    modal: bool,
    escapes: usize,
    /// `on_key` giữ Ctrl+Alt+Shift+phím cho app.
    grab: bool,
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Dock(action) => {
                self.sent.push(action.clone());
                if !self.ignore {
                    self.tree.apply(action).expect("lệnh hợp lệ");
                }
            }
            Msg::Disable => self.disabled = true,
            Msg::OpenModal => self.modal = true,
            Msg::Nothing => {}
        }
    }

    fn view(&self) -> Element<Msg> {
        let tab = |key: &Key| DockTab::new(key.as_str()).closable(true);
        let content = |key: &Key| {
            let body = Element::column(vec![Element::button(key.as_str(), Msg::Nothing)]);
            if !self.modal {
                return body;
            }
            let dialog = Element::modal(Modal::new(Element::label("Hỏi")));
            Element::stack(vec![body, dialog])
        };
        Element::dock(Dock::new(&self.tree, tab, content, Msg::Dock)).disabled(self.disabled)
    }

    fn on_key(&mut self, press: &KeyPress, _cx: &mut macon_ui::app::UiCx<'_>) -> EventFlow {
        self.escapes += usize::from(press.key == InputKey::Named(NamedKey::Escape));
        let m = press.modifiers;
        if self.grab && m.ctrl && m.alt && m.shift {
            return EventFlow::Handled;
        }
        EventFlow::Continue
    }
}

fn tabs(panels: &[&str]) -> DockSpec {
    DockSpec::Tabs {
        panels: panels.iter().map(|name| Key::new(*name)).collect(),
        active: 0,
    }
}

fn split(axis: SplitAxis, ratio: f32, first: DockSpec, second: DockSpec) -> DockSpec {
    DockSpec::Split {
        axis,
        ratio,
        first: Box::new(first),
        second: Box::new(second),
    }
}

/// `a, b, e` bên trái; bên phải `c` trên `d`. Dock chiếm cả cửa sổ 1008 × 608.
fn start() -> Harness<App> {
    let right = split(SplitAxis::Column, 0.5, tabs(&["c"]), tabs(&["d"]));
    with(split(SplitAxis::Row, 0.5, tabs(&["a", "b", "e"]), right))
}

fn with(spec: DockSpec) -> Harness<App> {
    let app = App {
        tree: DockTree::from_spec(spec).expect("bố cục hợp lệ"),
        sent: Vec::new(),
        ignore: false,
        disabled: false,
        modal: false,
        escapes: 0,
        grab: false,
    };
    Harness::new(app, Size::new(1008.0, 608.0))
}

fn button(h: &mut Harness<App>, button: PointerButton, state: ButtonState, at: Point) {
    h.send(PlatformEvent::PointerButton {
        button,
        state,
        position: at,
    });
}

fn press(h: &mut Harness<App>, at: Point) {
    h.hover(at);
    button(h, PointerButton::Primary, ButtonState::Pressed, at);
}

fn release(h: &mut Harness<App>, at: Point) {
    button(h, PointerButton::Primary, ButtonState::Released, at);
}

/// Kéo từ `from` tới `to` rồi nhả.
fn drag(h: &mut Harness<App>, from: Point, to: Point) {
    press(h, from);
    h.hover(Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0));
    h.hover(to);
    release(h, to);
}

fn group(h: &Harness<App>, panel: &str) -> GroupId {
    h.app().tree.group_of(&Key::new(panel)).expect("nhóm")
}

fn bar_id(h: &Harness<App>, panel: &str) -> WidgetId {
    WidgetId::root().keyed_child(dock_tabs_key(group(h, panel)))
}

fn bar(h: &Harness<App>, panel: &str) -> Rect {
    h.rect_of(&bar_id(h, panel)).expect("thanh tab")
}

fn content(h: &Harness<App>, panel: &str) -> Rect {
    let id = WidgetId::root().keyed_child(dock_panel_key(&Key::new(panel)));
    h.rect_of(&id).expect("nội dung")
}

/// Thứ tự các bảng, theo nhóm.
fn layout(h: &Harness<App>) -> String {
    fn walk(spec: &DockSpec, out: &mut String) {
        match spec {
            DockSpec::Empty => out.push('-'),
            DockSpec::Tabs { panels, .. } => {
                out.push('[');
                panels.iter().for_each(|p| out.push_str(p.as_str()));
                out.push(']');
            }
            DockSpec::Split {
                axis,
                first,
                second,
                ..
            } => {
                out.push(if *axis == SplitAxis::Row { 'R' } else { 'C' });
                walk(first, out);
                walk(second, out);
            }
        }
    }
    let mut out = String::new();
    walk(&h.app().tree.to_spec(), &mut out);
    out
}

/// Điểm trên thân tab của `panel`: ngay trên nhãn đã vẽ của nó.
fn tab_point(h: &mut Harness<App>, panel: &str) -> Point {
    let bar = bar(h, panel);
    let mut texts = Vec::new();
    fn collect(list: &DisplayList, out: &mut Vec<(String, Point)>) {
        for p in list.iter() {
            match p {
                Primitive::Text(t) => out.push((t.text.to_string(), t.origin)),
                Primitive::Clip(group) => collect(group.content(), out),
                _ => {}
            }
        }
    }
    collect(h.render(), &mut texts);
    let found = texts.iter().find(|(text, at)| {
        text == panel
            && at.y < bar.origin.y + bar.size.height
            && at.x >= bar.origin.x
            && at.x < bar.origin.x + bar.size.width
            && at.y >= bar.origin.y
    });
    let (_, at) = found.expect("nhãn tab");
    Point::new(at.x + 3.0, bar.origin.y + bar.size.height / 2.0)
}

fn rects(h: &mut Harness<App>) -> Vec<Rect> {
    fn collect(list: &DisplayList, out: &mut Vec<Rect>) {
        for p in list.iter() {
            match p {
                Primitive::Rect(r) => out.push(r.rect),
                Primitive::Clip(group) => collect(group.content(), out),
                _ => {}
            }
        }
    }
    let mut out = Vec::new();
    collect(h.render(), &mut out);
    out
}

fn at(rect: Rect, x: f32, y: f32) -> Point {
    Point::new(
        rect.origin.x + rect.size.width * x,
        rect.origin.y + rect.size.height * y,
    )
}

fn moved(panel: &str, to: DockTarget) -> DockAction {
    DockAction::Move {
        panel: Key::new(panel),
        to,
    }
}

#[test]
fn a_tab_dropped_on_another_bar_joins_that_group_at_the_pointer() {
    let mut h = start();
    let (from, c) = (tab_point(&mut h, "b"), tab_point(&mut h, "c"));
    let target = group(&h, "c");
    let start_of_c = Point::new(bar(&h, "c").origin.x + 2.0, c.y);
    drag(&mut h, from, start_of_c);
    let first = moved(
        "b",
        DockTarget::Group {
            group: target,
            index: 0,
        },
    );
    assert_eq!(h.app().sent, [first]);
    assert_eq!(layout(&h), "R[ae]C[bc][d]");
    let from = tab_point(&mut h, "e");
    let end = at(bar(&h, "c"), 0.95, 0.5);
    drag(&mut h, from, end);
    assert_eq!(layout(&h), "R[a]C[bce][d]");
}

#[test]
fn a_tab_moves_inside_its_own_bar_and_dropping_it_in_place_sends_nothing() {
    let mut h = start();
    let (a, b, e) = (
        tab_point(&mut h, "a"),
        tab_point(&mut h, "b"),
        tab_point(&mut h, "e"),
    );
    drag(&mut h, a, Point::new(a.x + 12.0, a.y));
    assert_eq!(h.app().sent, []);
    // Quá nửa tab `e`: đứng sau nó.
    drag(&mut h, a, Point::new(e.x + (e.x - b.x) * 0.8, e.y));
    assert_eq!(layout(&h), "R[bea]C[c][d]");
    let last = tab_point(&mut h, "a");
    drag(&mut h, last, Point::new(2.0, last.y));
    assert_eq!(layout(&h), "R[abe]C[c][d]");
}

#[test]
fn dropping_on_a_side_of_a_group_splits_it_and_on_its_middle_joins_it() {
    let sides = [
        (DockSide::Left, 0.1, 0.5, "R[ae]CR[b][c][d]"),
        (DockSide::Right, 0.85, 0.5, "R[ae]CR[c][b][d]"),
        (DockSide::Top, 0.5, 0.1, "R[ae]CC[b][c][d]"),
        (DockSide::Bottom, 0.5, 0.9, "R[ae]CC[c][b][d]"),
    ];
    for (side, x, y, want) in sides {
        let mut h = start();
        let (from, target) = (tab_point(&mut h, "b"), group(&h, "c"));
        let to = at(content(&h, "c"), x, y);
        drag(&mut h, from, to);
        let want_action = moved(
            "b",
            DockTarget::Beside {
                group: target,
                side,
            },
        );
        assert_eq!(h.app().sent, [want_action]);
        assert_eq!(layout(&h), want);
    }
    let mut h = start();
    let from = tab_point(&mut h, "b");
    let to = at(content(&h, "d"), 0.5, 0.5);
    drag(&mut h, from, to);
    assert_eq!(layout(&h), "R[ae]C[c][db]");
}

#[test]
fn dropping_at_the_outer_edge_makes_a_new_cell_there() {
    let edges = [
        (DockSide::Left, 3.0, 300.0),
        (DockSide::Right, 1004.0, 200.0),
        (DockSide::Bottom, 700.0, 604.0),
        (DockSide::Top, 700.0, 2.0),
        // Kéo quá mép cửa sổ một chút vẫn là mép đó.
        (DockSide::Top, 700.0, -9.0),
    ];
    for (side, x, y) in edges {
        let mut h = start();
        let from = tab_point(&mut h, "b");
        drag(&mut h, from, Point::new(x, y));
        assert_eq!(h.app().sent, [moved("b", DockTarget::Edge(side))]);
    }
    let mut h = start();
    let from = tab_point(&mut h, "b");
    drag(&mut h, from, Point::new(700.0, -200.0));
    assert_eq!(h.app().sent, [], "xa ngoài dock");
}

#[test]
fn a_small_move_is_still_a_click() {
    let mut h = start();
    let from = tab_point(&mut h, "b");
    drag(&mut h, from, Point::new(from.x + 3.0, from.y + 2.0));
    assert_eq!(h.app().sent, [DockAction::Activate(Key::new("b"))]);
}

#[test]
fn a_preview_follows_the_drag_without_view_and_goes_away() {
    let mut h = start();
    let from = tab_point(&mut h, "b");
    let before = rects(&mut h);
    let c = content(&h, "c");
    press(&mut h, from);
    let views = h.view_count();
    h.hover(at(c, 0.5, 0.5));
    let shown = rects(&mut h);
    assert!(shown.contains(&c) && !before.contains(&c), "{shown:?}");
    // Nửa phải của cả nhóm (thanh tab và nội dung).
    h.hover(at(c, 0.9, 0.5));
    let half = rects(&mut h);
    assert!(!half.contains(&c));
    let top = bar(&h, "c").origin.y;
    let is_half = |r: &Rect| {
        (r.origin.x - at(c, 0.5, 0.0).x).abs() <= 1.0
            && r.origin.y == top
            && (r.size.width - c.size.width / 2.0).abs() <= 1.0
    };
    assert!(half.iter().any(is_half), "{half:?}");
    assert_eq!(h.view_count(), views, "kéo không gọi view");
    h.key(NamedKey::Escape);
    let after = rects(&mut h);
    assert!(!after.contains(&c) && !after.iter().any(is_half));
}

#[test]
fn escape_cancels_the_drag_and_reaches_nobody_else() {
    let mut h = start();
    let from = tab_point(&mut h, "b");
    let to = at(content(&h, "c"), 0.5, 0.5);
    press(&mut h, from);
    h.hover(to);
    h.key(NamedKey::Escape);
    assert_eq!(h.app().escapes, 0);
    h.hover(Point::new(to.x + 20.0, to.y));
    release(&mut h, to);
    assert_eq!(h.app().sent, []);
    h.key(NamedKey::Escape);
    assert_eq!(h.app().escapes, 1, "hết kéo thì Esc lại của app");
    drag(&mut h, from, to);
    assert_eq!(h.app().sent.len(), 1, "lần kéo sau chạy bình thường");
}

fn escape_key(h: &mut Harness<App>, state: ButtonState, repeat: bool) {
    let key = InputKey::Named(NamedKey::Escape);
    h.send(PlatformEvent::key(key, state, repeat, Default::default()));
}

#[test]
fn the_repeats_of_the_cancelling_escape_reach_nobody_until_it_is_released() {
    let mut h = start();
    let from = tab_point(&mut h, "b");
    let to = at(content(&h, "c"), 0.5, 0.5);
    press(&mut h, from);
    h.hover(to);
    escape_key(&mut h, ButtonState::Pressed, false);
    escape_key(&mut h, ButtonState::Pressed, true);
    release(&mut h, to);
    escape_key(&mut h, ButtonState::Pressed, true);
    assert_eq!(h.app().escapes, 0);
    escape_key(&mut h, ButtonState::Released, false);
    escape_key(&mut h, ButtonState::Pressed, false);
    escape_key(&mut h, ButtonState::Pressed, true);
    assert_eq!(h.app().escapes, 2, "lần nhấn mới lại là của app");
}

#[test]
fn an_escape_held_since_before_the_drag_is_swallowed_once_it_cancels() {
    let mut h = start();
    let from = tab_point(&mut h, "b");
    let to = at(content(&h, "c"), 0.5, 0.5);
    escape_key(&mut h, ButtonState::Pressed, false);
    press(&mut h, from);
    h.hover(to);
    escape_key(&mut h, ButtonState::Pressed, true);
    escape_key(&mut h, ButtonState::Pressed, true);
    release(&mut h, to);
    assert_eq!(h.app().sent, []);
    assert_eq!(h.app().escapes, 1, "chỉ lần nhấn trước khi kéo");
}

#[test]
fn a_drag_cut_short_sends_nothing() {
    type Cut = fn(&mut Harness<App>);
    let cuts: [(&str, Cut); 4] = [
        ("cửa sổ mất focus", |h| {
            h.window_focus(false);
        }),
        ("nhấn nút khác", |h| {
            let at = Point::new(700.0, 200.0);
            button(h, PointerButton::Secondary, ButtonState::Pressed, at);
        }),
        ("dock bị vô hiệu", |h| {
            h.post([Msg::Disable]);
        }),
        ("bảng bị đóng", |h| {
            h.post([Msg::Dock(DockAction::Close(Key::new("b")))]);
        }),
    ];
    for (what, cut) in cuts {
        let mut h = start();
        let from = tab_point(&mut h, "b");
        let to = at(content(&h, "c"), 0.5, 0.5);
        press(&mut h, from);
        h.hover(to);
        cut(&mut h);
        let c = content(&h, "c");
        assert!(
            !rects(&mut h).contains(&c),
            "{what}: hình xem trước còn lại"
        );
        h.hover(Point::new(to.x + 9.0, to.y));
        release(&mut h, to);
        let moves = h.app().sent.iter();
        let moves = moves
            .filter(|a| matches!(a, DockAction::Move { .. }))
            .count();
        assert_eq!(moves, 0, "{what}");
    }
}

/// ui#136: lần chạm bị huỷ là `PointerLeft` rồi nhả.
#[test]
fn a_cancelled_touch_drops_no_tab_and_the_mouse_may_leave_and_return() {
    for back in [false, true] {
        let mut h = start();
        let from = tab_point(&mut h, "b");
        let c = content(&h, "c");
        let to = at(c, 0.5, 0.5);
        let before = layout(&h);
        press(&mut h, from);
        h.hover(to);
        h.send(PlatformEvent::PointerLeft);
        if back {
            h.hover(to);
        }
        release(&mut h, to);
        assert_eq!(h.ui_app().runtime().capture().owner(), None);
        assert!(!rects(&mut h).contains(&c), "hình xem trước còn lại");
        if back {
            assert_eq!(h.app().sent.len(), 1);
            assert_ne!(layout(&h), before);
        } else {
            assert_eq!(h.app().sent, []);
            assert_eq!(layout(&h), before);
        }
    }
}

#[test]
fn a_lone_panel_has_nowhere_to_go_and_the_close_button_does_not_drag() {
    let mut h = with(tabs(&["a"]));
    let from = tab_point(&mut h, "a");
    for to in [
        Point::new(500.0, 300.0),
        Point::new(3.0, 300.0),
        Point::new(900.0, 300.0),
    ] {
        drag(&mut h, from, to);
    }
    assert_eq!(h.app().sent, []);
}

#[test]
fn an_app_that_refuses_the_move_keeps_its_layout() {
    let mut h = start();
    h.app_mut().ignore = true;
    let from = tab_point(&mut h, "b");
    let to = at(content(&h, "c"), 0.5, 0.5);
    drag(&mut h, from, to);
    assert_eq!(h.app().sent.len(), 1);
    assert_eq!(layout(&h), "R[abe]C[c][d]");
}

#[test]
fn the_keyboard_moves_the_selected_tab_between_groups_and_splits() {
    let mut h = start();
    h.press("Tab");
    assert_eq!(h.focused(), Some(bar_id(&h, "a")));
    h.press("Ctrl+Shift+ArrowRight");
    assert_eq!(layout(&h), "R[bae]C[c][d]");
    h.press("Ctrl+Shift+ArrowRight");
    h.press("Ctrl+Shift+ArrowRight");
    assert_eq!(
        layout(&h),
        "R[be]C[ac][d]",
        "hết thanh thì sang đầu nhóm kế"
    );
    assert_eq!(h.focused(), Some(bar_id(&h, "a")), "focus đi theo tab");
    h.press("Ctrl+Shift+ArrowLeft");
    assert_eq!(layout(&h), "R[bea]C[c][d]");
    h.press("Alt+Shift+ArrowDown");
    assert_eq!(layout(&h), "RC[be][a]C[c][d]");
    // `a` nay ở nhóm riêng, focus ở lại nhóm cũ; nhóm đó đứng đầu nên không còn chỗ nào phía trước.
    assert_eq!(h.focused(), Some(bar_id(&h, "b")));
    h.press("Ctrl+Shift+ArrowLeft");
    let sent = h.app().sent.len();
    h.press("Ctrl+Shift+ArrowLeft");
    assert_eq!(h.app().sent.len(), sent);
    // Nhóm một tab không chia được chính nó.
    let mut h = with(tabs(&["a"]));
    h.press("Tab");
    h.press("Alt+Shift+ArrowDown");
    h.press("Ctrl+Shift+ArrowRight");
    assert_eq!(h.app().sent, []);
}

/// Mười hai tab `t00`..`t11` bên trái (tràn: 96 dp mỗi tab), `c, d` bên phải.
fn overflowing() -> Harness<App> {
    let names: Vec<String> = (0..12).map(|i| format!("t{i:02}")).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    with(split(SplitAxis::Row, 0.5, tabs(&names), tabs(&["c", "d"])))
}

const TAB: f32 = 96.0;

/// Độ lệch cuộn của thanh tab chứa `panel`.
fn offset(h: &Harness<App>, panel: &str) -> f32 {
    let state = h.ui_app().runtime().state(&bar_id(h, panel));
    state.expect("thanh tab").scroll_offset
}

/// Độ lệch lớn nhất của thanh trái: mười hai tab trong thanh trừ hai nút cuộn 24 dp.
fn last_offset(h: &Harness<App>) -> f32 {
    12.0 * TAB - (bar(h, "t00").size.width - 48.0)
}

/// Mép trái của vạch chỉ chỗ chèn trong thanh của `panel`, nếu đang vẽ.
fn caret(h: &mut Harness<App>, panel: &str) -> Option<f32> {
    let bar = bar(h, panel);
    let hit = |r: &&Rect| r.size.width == 3.0 && r.size.height == bar.size.height;
    rects(h).iter().find(hit).map(|r| r.origin.x)
}

const SECOND: Duration = Duration::from_secs(1);

/// Nhấn tại `from` và giữ tới khi hẹn nhấp đúp của lần nhấn đã hết: hẹn còn chờ sau đó chỉ có thể là hẹn tự cuộn.
fn grab(h: &mut Harness<App>, from: Point) {
    press(h, from);
    h.advance(SECOND);
    assert_eq!(h.host().pending_timers(), 0);
}

#[test]
fn a_tab_held_at_the_end_of_an_overflowing_bar_scrolls_it_and_drops_after_the_last_tab() {
    let mut h = overflowing();
    let from = tab_point(&mut h, "c");
    let end = at(bar(&h, "t00"), 0.99, 0.5);
    grab(&mut h, from);
    h.hover(end);
    assert_eq!(offset(&h, "t00"), 0.0);
    let views = h.view_count();
    // Con trỏ đứng yên từ đây.
    h.advance(SECOND / 5);
    let early = offset(&h, "t00");
    assert!(early > 0.0 && early < last_offset(&h), "{early}");
    h.advance(SECOND * 5);
    assert_eq!(offset(&h, "t00"), last_offset(&h));
    assert_eq!(h.view_count(), views, "cuộn không gọi view");
    // Tới mép: không còn hẹn, không vẽ nữa.
    assert_eq!(h.host().pending_timers(), 0);
    let draws = h.draw_count();
    h.advance(SECOND);
    assert_eq!(h.draw_count(), draws);
    let group = group(&h, "t00");
    release(&mut h, end);
    let to = DockTarget::Group { group, index: 12 };
    assert_eq!(h.app().sent, [moved("c", to)]);
}

#[test]
fn a_tab_held_at_the_start_scrolls_back_and_the_middle_of_the_bar_does_not_scroll() {
    let mut h = overflowing();
    let from = tab_point(&mut h, "c");
    let bar = bar(&h, "t00");
    grab(&mut h, from);
    h.hover(at(bar, 0.5, 0.5));
    h.advance(SECOND);
    assert_eq!(offset(&h, "t00"), 0.0);
    assert_eq!(h.host().pending_timers(), 0);
    h.hover(at(bar, 0.99, 0.5));
    h.advance(SECOND * 5);
    assert_eq!(offset(&h, "t00"), last_offset(&h));
    h.hover(at(bar, 0.01, 0.5));
    h.advance(SECOND * 5);
    assert_eq!(offset(&h, "t00"), 0.0);
    assert_eq!(h.host().pending_timers(), 0);
}

#[test]
fn a_bar_that_fits_never_starts_the_scroll_timer() {
    let mut h = start();
    let from = tab_point(&mut h, "c");
    grab(&mut h, from);
    h.hover(at(bar(&h, "a"), 0.99, 0.5));
    assert_eq!(h.host().pending_timers(), 0);
}

#[test]
fn the_tab_being_dragged_may_scroll_out_of_its_own_bar() {
    let mut h = overflowing();
    let from = tab_point(&mut h, "t00");
    let end = at(bar(&h, "t00"), 0.99, 0.5);
    grab(&mut h, from);
    h.hover(end);
    h.advance(SECOND * 5);
    assert_eq!(offset(&h, "t00"), last_offset(&h));
    let group = group(&h, "t00");
    release(&mut h, end);
    let to = DockTarget::Group { group, index: 11 };
    assert_eq!(h.app().sent, [moved("t00", to)]);
}

#[test]
fn the_scroll_stops_when_the_drag_leaves_ends_or_loses_its_bar() {
    type Cut = fn(&mut Harness<App>);
    let cuts: [(&str, Cut); 8] = [
        ("sang nội dung", |h| {
            let c = content(h, "t00");
            h.hover(at(c, 0.5, 0.5));
        }),
        ("con trỏ rời cửa sổ", |h| {
            h.send(PlatformEvent::PointerLeft);
        }),
        ("Esc", |h| {
            h.key(NamedKey::Escape);
        }),
        ("nhả", |h| {
            let end = at(bar(h, "t00"), 0.99, 0.5);
            h.app_mut().ignore = true;
            release(h, end);
        }),
        ("cửa sổ mất focus", |h| {
            h.window_focus(false);
        }),
        ("dock bị vô hiệu", |h| {
            h.post([Msg::Disable]);
        }),
        ("modal mở", |h| {
            h.post([Msg::OpenModal]);
        }),
        ("app bỏ tab đang kéo", |h| {
            h.post([Msg::Dock(DockAction::Close(Key::new("c")))]);
        }),
    ];
    for (what, cut) in cuts {
        let mut h = overflowing();
        let from = tab_point(&mut h, "c");
        grab(&mut h, from);
        h.hover(at(bar(&h, "t00"), 0.99, 0.5));
        h.advance(SECOND / 5);
        assert_eq!(h.host().pending_timers(), 1, "{what}");
        cut(&mut h);
        assert_eq!(h.host().pending_timers(), 0, "{what}");
        let (stopped, draws) = (offset(&h, "t00"), h.draw_count());
        assert!(stopped > 0.0 && stopped < last_offset(&h), "{what}");
        h.advance(SECOND);
        assert_eq!(offset(&h, "t00"), stopped, "{what}");
        assert_eq!(h.draw_count(), draws, "{what}");
    }
}

#[test]
fn an_app_that_removes_the_scrolling_bar_stops_the_scroll() {
    let mut h = overflowing();
    let from = tab_point(&mut h, "c");
    grab(&mut h, from);
    h.hover(at(bar(&h, "t00"), 0.99, 0.5));
    h.advance(SECOND / 5);
    let close = |i| Msg::Dock(DockAction::Close(Key::new(format!("t{i:02}"))));
    h.post((0..12).map(close));
    assert_eq!(layout(&h), "[cd]");
    assert_eq!(h.host().pending_timers(), 0);
    let draws = h.draw_count();
    h.advance(SECOND);
    assert_eq!(h.draw_count(), draws);
}

#[test]
fn the_insertion_mark_follows_the_scroll_under_a_still_pointer() {
    let mut h = overflowing();
    let from = tab_point(&mut h, "c");
    let left = bar(&h, "t00");
    let middle = at(left, 0.5, 0.5);
    // Vạch (rộng 3 dp) đứng giữa mép của một tab.
    let on_a_tab_edge = |h: &mut Harness<App>| {
        let x = caret(h, "t00").expect("vạch chèn") + 1.5;
        let along = x - (left.origin.x + 24.0) + offset(h, "t00");
        assert!(((along / TAB).round() * TAB - along).abs() < 0.1, "{along}");
    };
    grab(&mut h, from);
    h.hover(middle);
    on_a_tab_edge(&mut h);
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Lines { x: 0.0, y: -1.0 },
        position: middle,
    });
    assert!(offset(&h, "t00") > 0.0);
    on_a_tab_edge(&mut h);
}

#[test]
fn the_preview_follows_a_new_layout_under_a_still_pointer() {
    let mut h = start();
    let from = tab_point(&mut h, "b");
    grab(&mut h, from);
    h.hover(at(content(&h, "c"), 0.5, 0.5));
    let before = content(&h, "c");
    h.send(PlatformEvent::Resized {
        size: Size::new(1008.0, 640.0),
        scale_factor: 1.0,
    });
    let after = content(&h, "c");
    assert_ne!(before, after);
    let shown = rects(&mut h);
    assert!(shown.contains(&after) && !shown.contains(&before));
}

#[test]
fn the_preview_goes_away_while_the_pointer_is_outside_the_window() {
    let mut h = start();
    let from = tab_point(&mut h, "b");
    let c = content(&h, "c");
    grab(&mut h, from);
    h.hover(at(c, 0.5, 0.5));
    assert!(rects(&mut h).contains(&c));
    h.send(PlatformEvent::PointerLeft);
    assert!(!rects(&mut h).contains(&c));
    h.hover(at(c, 0.5, 0.5));
    assert!(rects(&mut h).contains(&c), "quay vào thì lần kéo còn");
}

#[test]
fn the_keyboard_moves_the_selected_tab_to_an_outer_edge() {
    let edges = [
        ("ArrowLeft", DockSide::Left),
        ("ArrowRight", DockSide::Right),
        ("ArrowUp", DockSide::Top),
        ("ArrowDown", DockSide::Bottom),
    ];
    for (key, side) in edges {
        let mut h = start();
        h.press("Tab");
        h.press(&format!("Ctrl+Alt+Shift+{key}"));
        assert_eq!(h.app().sent, [moved("a", DockTarget::Edge(side))]);
    }
    // Bảng duy nhất của dock: mép nào cũng là chỗ cũ.
    let mut h = with(tabs(&["a"]));
    h.press("Tab");
    h.press("Ctrl+Alt+Shift+ArrowLeft");
    assert_eq!(h.app().sent, []);
}

#[test]
fn the_app_sees_the_edge_keys_first() {
    let mut h = start();
    h.app_mut().grab = true;
    h.press("Tab");
    h.press("Ctrl+Alt+Shift+ArrowLeft");
    assert_eq!(h.app().sent, []);
}

#[test]
fn focus_follows_the_last_panel_out_of_its_group() {
    // Chuột, tới chỗ tách và tới một nhóm đang có.
    for (x, y, want) in [(0.5, 0.9, "RC[abe][c][d]"), (0.5, 0.5, "R[abec][d]")] {
        let mut h = start();
        let from = tab_point(&mut h, "c");
        let to = at(content(&h, "a"), x, y);
        drag(&mut h, from, to);
        assert_eq!(layout(&h), want);
        assert_eq!(h.focused(), Some(bar_id(&h, "c")), "{want}");
    }
    // Bàn phím, tới mép dock.
    let mut h = start();
    let c = tab_point(&mut h, "c");
    h.click_at(c);
    h.press("Ctrl+Alt+Shift+ArrowLeft");
    assert_eq!(layout(&h), "R[c]R[abe][d]");
    assert_eq!(h.focused(), Some(bar_id(&h, "c")));
}

#[test]
fn focus_stays_when_the_group_remains_or_the_app_refuses() {
    let mut h = start();
    let from = tab_point(&mut h, "b");
    let old = bar_id(&h, "a");
    let to = at(content(&h, "c"), 0.5, 0.5);
    drag(&mut h, from, to);
    assert_eq!(h.focused(), Some(old));
    let mut h = start();
    h.app_mut().ignore = true;
    let from = tab_point(&mut h, "c");
    let old = bar_id(&h, "c");
    let to = at(content(&h, "a"), 0.5, 0.5);
    drag(&mut h, from, to);
    assert_eq!(h.focused(), Some(old.clone()));
    // Yêu cầu cũ không sống tới lần sau: đóng `c` thì focus không nhảy đi đâu.
    h.app_mut().ignore = false;
    h.post([Msg::Dock(DockAction::Close(Key::new("c")))]);
    assert_eq!(h.focused(), None);
}

/// Phím dời tab của `Dock` là phím mà thanh tab dùng, nên vòng focus hiện lại sau cú nhấp, kể cả khi tab đã ở đầu mút.
#[test]
fn a_key_that_moves_a_tab_shows_the_focus_ring_after_a_click() {
    let mut h = start();
    let ring = h.app().theme().colors.focus_ring;
    let rings = |h: &Harness<App>| {
        let list = h.presented().expect("đã present");
        list.iter()
            .filter(|p| {
                matches!(p, Primitive::Rect(r) if r.border.as_ref().is_some_and(|b| b.color == ring))
            })
            .count()
    };
    let tab = tab_point(&mut h, "a");
    h.click_at(tab);
    assert_eq!(h.focused(), Some(bar_id(&h, "a")));
    assert_eq!(rings(&h), 0);
    h.press("Ctrl+Shift+ArrowLeft");
    assert_eq!(h.focused(), Some(bar_id(&h, "a")));
    assert_eq!(rings(&h), 1);
}

/// Golden của cả khung khi đang giữ tab `b` trên `to` (chưa nhả).
fn golden_preview(name: &str, to: impl Fn(&Harness<App>) -> Point) {
    let mut h = start();
    let from = tab_point(&mut h, "b");
    let to = to(&h);
    press(&mut h, from);
    h.hover(Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0));
    h.hover(to);
    let clear = h.app().theme().colors.background;
    let list = h.render();
    let issues = audit_text_contrast(list, clear);
    assert!(issues.is_empty(), "{name}: {issues:#?}");
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/dock")
        .join(format!("{name}.txt"));
    assert_golden(path, &dump_display_list(list));
}

#[test]
fn golden_preview_over_the_middle_of_a_group() {
    golden_preview("preview_middle_light", |h| at(content(h, "d"), 0.5, 0.5));
}

#[test]
fn golden_preview_on_a_side_of_a_group() {
    golden_preview("preview_side_light", |h| at(content(h, "c"), 0.85, 0.5));
}

#[test]
fn golden_preview_at_the_outer_edge() {
    golden_preview("preview_edge_light", |_| Point::new(3.0, 300.0));
}
