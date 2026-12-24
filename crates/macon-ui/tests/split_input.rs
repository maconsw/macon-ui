//! Test input của `SplitPane` (U-SPLIT) qua `Harness`: kéo vạch, cỡ tạm, lúc phát `on_resize`, huỷ lần kéo, phím, focus và vùng
//! bấm. Layout và vẽ ở `tests/split.rs`, mẫu bảng ở `tests/split_table.rs`.

use macon_ui::app::UiCx;
use macon_ui::components::Element;
use macon_ui::engine::display_list::DisplayList;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{
    ButtonState, CursorIcon, Key as InputKey, Modifiers, NamedKey, PointerButton, ScrollDelta,
};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{Insets, LayoutNode, Length};
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::testing::{Harness, audit_targets};
use macon_ui::themes::Theme;
use macon_ui::widgets::canvas::{Canvas, CanvasEvent};
use macon_ui::widgets::list::ListItem;
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::split::{Pane, SplitAxis, SplitPane, splitter_key};
use macon_ui::widgets::text_input::TextInput;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Sized(Vec<f32>),
    /// Canvas nhận `Resized`.
    Canvas(Size),
    /// Không đổi gì, chỉ làm `view` dựng lại.
    Tick,
    OpenModal,
    Disable,
    DropLast,
    /// Đổi trục từ ngang sang dọc.
    Turn,
    /// Đổi khoá của `split_pane`.
    Rename,
    /// `UiCx::focus` tới vạch này bằng `splitter_key`.
    Focus(usize),
}

/// Nội dung của ô 0; các ô khác trống.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Content {
    Blank,
    Input,
    Canvas,
    /// Vùng cuộn cao 1000 dp.
    Scroll,
    /// Vùng cuộn chứa một canvas cao hơn nó và hẹp hơn nó (con lăn trên canvas thì canvas nhận).
    ScrolledCanvas,
    /// Danh sách ảo 1000 hàng 20 dp.
    Rows,
}

struct App {
    axis: SplitAxis,
    key: &'static str,
    /// Cao theo cỡ các ô (`Hug`), trong một `ScrollView`.
    hug: bool,
    /// `(cố định, cỡ, min)` của mỗi ô.
    panes: Vec<(bool, f32, f32)>,
    content: Content,
    padding: f32,
    live: bool,
    /// Nhận `Sized` mà không lưu.
    ignore: bool,
    disabled: bool,
    modal: bool,
    sent: Vec<Vec<f32>>,
    canvas: Vec<Size>,
    /// Bề dày vạch của theme.
    splitter: f32,
    /// Số `TextInput` lọt tới app.
    leaked: usize,
}

impl App {
    fn new(panes: &[(bool, f32, f32)]) -> Self {
        Self {
            axis: SplitAxis::Row,
            key: "split",
            hug: false,
            panes: panes.to_vec(),
            content: Content::Blank,
            padding: 0.0,
            live: false,
            ignore: false,
            disabled: false,
            modal: false,
            sent: Vec::new(),
            canvas: Vec::new(),
            splitter: 8.0,
            leaked: 0,
        }
    }

    /// 200 dp, phần còn lại, 200 dp; trong cửa sổ [`WINDOW`] cả ba ô cùng 200 dp.
    fn three() -> Self {
        Self::new(&[(true, 200.0, 48.0), (false, 1.0, 48.0), (true, 200.0, 48.0)])
    }

    fn holding(content: Content) -> Self {
        Self {
            content,
            ..Self::three()
        }
    }

    fn first(&self) -> Element<Msg> {
        let fill = |e: Element<Msg>| e.width(Length::Fill(1.0)).height(Length::Fill(1.0));
        let canvas = || {
            Canvas::new(|_| DisplayList::new()).on_event(|event| match event {
                CanvasEvent::Resized { size, .. } => Some(Msg::Canvas(size)),
                _ => None,
            })
        };
        match self.content {
            Content::Blank => Element::stack(vec![]),
            Content::Input => Element::text_input(TextInput::new("chữ", |_| Msg::Tick)),
            Content::Canvas => fill(Element::canvas(canvas())),
            Content::Scroll => {
                let tall = Element::stack(vec![]).height(Length::Fixed(1000.0));
                fill(Element::scroll_view(vec![tall]))
            }
            Content::ScrolledCanvas => {
                let tall = Element::canvas(canvas())
                    .width(Length::Fixed(61.3))
                    .height(Length::Fixed(333.3));
                fill(Element::scroll_view(vec![tall]))
            }
            Content::Rows => fill(Element::scroll_view(vec![Element::virtual_list(
                VirtualList::new(
                    1000,
                    RowHeight::Fixed(20.0),
                    |i| Key::new(format!("r{i}")),
                    |i| VirtualRow::Item {
                        item: ListItem::new(format!("r{i}"), "hàng", Msg::Tick),
                        header: None,
                    },
                ),
            )])),
        }
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Sized(sizes) => {
                if !self.ignore {
                    for (pane, size) in self.panes.iter_mut().zip(&sizes) {
                        pane.1 = *size;
                    }
                }
                self.sent.push(sizes);
            }
            Msg::Canvas(size) => self.canvas.push(size),
            Msg::Tick | Msg::Focus(_) => {}
            Msg::OpenModal => self.modal = true,
            Msg::Disable => self.disabled = true,
            Msg::DropLast => {
                self.panes.pop();
            }
            Msg::Turn => self.axis = SplitAxis::Column,
            Msg::Rename => self.key = "other",
        }
    }

    fn view(&self) -> Element<Msg> {
        let panes = self
            .panes
            .iter()
            .enumerate()
            .map(|(i, &(fixed, size, min))| {
                let content = if i == 0 {
                    self.first()
                } else {
                    Element::stack(vec![])
                };
                let pane = if fixed {
                    Pane::fixed(content, size)
                } else {
                    Pane::fill(content, size)
                };
                pane.min(min)
            });
        let split = match self.axis {
            SplitAxis::Column => SplitPane::column(panes.collect(), Msg::Sized),
            _ => SplitPane::row(panes.collect(), Msg::Sized),
        };
        let mut split = Element::split_pane(split.live(self.live))
            .with_key(self.key)
            .disabled(self.disabled)
            .padding(Insets::all(self.padding));
        if self.hug {
            split = Element::scroll_view(vec![split.height(Length::Hug)])
                .width(Length::Fill(1.0))
                .height(Length::Fill(1.0));
        }
        let mut layers = vec![split];
        if self.modal {
            layers.push(Element::modal(Modal::new(Element::label("Hộp thoại"))));
        }
        Element::stack(layers)
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        if let Msg::Focus(divider) = msg {
            assert!(cx.focus(&splitter(divider)));
        }
        self.update(msg);
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        self.leaked += usize::from(matches!(event, PlatformEvent::TextInput(_)));
        EventFlow::Continue
    }

    fn theme(&self) -> Theme {
        let mut theme = Theme::light();
        theme.controls.splitter_size = self.splitter;
        theme
    }
}

fn splitter(divider: usize) -> WidgetId {
    WidgetId::from_keys([Key::new("split"), splitter_key(divider)])
}

/// Ba ô 200 dp và hai vạch 8 dp.
const WINDOW: Size = Size {
    width: 616.0,
    height: 100.0,
};

fn start(app: App) -> Harness<App> {
    Harness::new(app, WINDOW)
}

fn button(state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    }
}

fn press(h: &mut Harness<App>, x: f32, y: f32) {
    h.send(button(ButtonState::Pressed, Point::new(x, y)));
}

fn release(h: &mut Harness<App>, x: f32, y: f32) {
    h.send(button(ButtonState::Released, Point::new(x, y)));
}

fn moved(x: f32, y: f32) -> PlatformEvent {
    let position = Point::new(x, y);
    PlatformEvent::PointerMoved { position }
}

fn drag(h: &mut Harness<App>, x: f32, y: f32) {
    h.send(moved(x, y));
}

fn split_index(h: &Harness<App>) -> usize {
    let is_split = |node: &LayoutNode| node.tag == "split_pane";
    h.layout().nodes().iter().position(is_split).expect("split")
}

/// Rect của các con của `split_pane`: ô 0, vạch 0, ô 1...
fn kids(h: &Harness<App>) -> Vec<Rect> {
    let split = split_index(h);
    let nodes = h.layout().nodes().iter();
    let kids = nodes.filter(|node| node.parent == Some(split));
    kids.map(|node| node.rect).collect()
}

/// Bề ngang của các ô.
fn widths(h: &Harness<App>) -> Vec<f32> {
    kids(h).iter().step_by(2).map(|r| r.size.width).collect()
}

fn rects(h: &Harness<App>) -> Vec<Rect> {
    h.layout().nodes().iter().map(|node| node.rect).collect()
}

fn find(h: &Harness<App>, tag: &str) -> (WidgetId, Rect) {
    let node = h.layout().nodes().iter().find(|node| node.tag == tag);
    let node = node.expect(tag);
    (node.id.clone(), node.rect)
}

#[test]
fn dragging_does_not_call_view() {
    let mut h = start(App::three());
    press(&mut h, 204.0, 50.0);
    let views = h.view_count();
    for step in 1..=20 {
        let by = step as f32;
        drag(&mut h, 204.0 + by, 50.0);
        let stats = h.ui_app().frame_stats();
        assert_eq!((stats.view_calls, stats.rebuilds), (0, 0));
        assert_eq!(stats.layout_passes, 1);
        assert_eq!(widths(&h), [200.0 + by, 200.0 - by, 200.0]);
    }
    assert_eq!(h.view_count(), views);
    assert!(h.app().sent.is_empty());
}

#[test]
fn release_sends_all_sizes_once() {
    let mut h = start(App::three());
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 214.0, 50.0);
    release(&mut h, 224.0, 50.0);
    assert_eq!(
        h.app().sent,
        [[220.0, 180.0, 200.0]],
        "gồm cả lần dời lúc nhả"
    );
    assert_eq!(widths(&h), [220.0, 180.0, 200.0]);
    drag(&mut h, 300.0, 50.0);
    assert_eq!(widths(&h), [220.0, 180.0, 200.0], "nhả rồi thì hết kéo");
}

#[test]
fn each_divider_of_four_columns_moves_only_its_neighbours() {
    for divider in 0..3 {
        let mut h = Harness::new(App::new(&[(false, 1.0, 48.0); 4]), Size::new(624.0, 100.0));
        assert_eq!(widths(&h), [150.0; 4]);
        let x = 154.0 + 158.0 * divider as f32;
        press(&mut h, x, 50.0);
        release(&mut h, x + 30.0, 50.0);
        let mut want = [150.0; 4];
        want[divider] = 180.0;
        want[divider + 1] = 120.0;
        assert_eq!(h.app().sent, [want]);
        assert_eq!(widths(&h), want);
    }
}

#[test]
fn rows_are_dragged_vertically() {
    let app = App {
        axis: SplitAxis::Column,
        ..App::three()
    };
    let mut h = Harness::new(app, Size::new(100.0, 616.0));
    press(&mut h, 50.0, 412.0);
    release(&mut h, 90.0, 402.0);
    assert_eq!(h.app().sent, [[200.0, 190.0, 210.0]]);
}

#[test]
fn nothing_jumps_on_release() {
    for scale in [1.0, 1.25, 1.5, 1.75] {
        for padding in [0.0, 7.3] {
            for by in [-41.7, 13.7, 90.2] {
                let app = App {
                    padding,
                    ..App::three()
                };
                let builder = Harness::builder(app, Size::new(641.3, 100.0));
                let mut h = builder.scale(scale).start();
                let bar = kids(&h)[1];
                let x = bar.origin.x + bar.size.width / 2.0;
                press(&mut h, x, 50.0);
                drag(&mut h, x + by, 50.0);
                let held = rects(&h);
                release(&mut h, x + by, 50.0);
                assert_eq!(h.app().sent.len(), 1);
                assert_eq!(rects(&h), held, "scale {scale}, đệm {padding}, dời {by}");
            }
        }
    }
}

#[test]
fn a_click_without_a_move_sends_nothing() {
    let mut h = start(App::three());
    press(&mut h, 204.0, 50.0);
    release(&mut h, 204.0, 50.0);
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 260.0, 50.0);
    release(&mut h, 204.0, 50.0);
    assert!(h.app().sent.is_empty(), "kéo rồi về chỗ cũ cũng không phát");
    assert_eq!(widths(&h), [200.0; 3]);
}

#[test]
fn the_drag_clamps_at_min_and_rejoins_the_pointer() {
    let mut h = start(App::new(&[
        (true, 200.0, 160.0),
        (false, 1.0, 48.0),
        (true, 200.0, 48.0),
    ]));
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 4.0, 50.0);
    assert_eq!(widths(&h), [160.0, 240.0, 200.0]);
    drag(&mut h, 150.0, 50.0);
    assert_eq!(
        widths(&h),
        [160.0, 240.0, 200.0],
        "con trỏ chưa về tới vạch"
    );
    drag(&mut h, 174.0, 50.0);
    assert_eq!(widths(&h), [170.0, 230.0, 200.0]);
}

#[test]
fn ignoring_the_resize_restores_the_old_sizes() {
    let mut h = start(App {
        ignore: true,
        ..App::three()
    });
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 244.0, 50.0);
    release(&mut h, 244.0, 50.0);
    assert_eq!(h.app().sent, [[240.0, 160.0, 200.0]]);
    assert_eq!(widths(&h), [200.0; 3]);
}

#[test]
fn a_rebuild_during_a_drag_keeps_the_live_sizes() {
    let mut h = start(App::three());
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 244.0, 50.0);
    let views = h.view_count();
    h.post([Msg::Tick]);
    assert!(h.view_count() > views);
    assert_eq!(widths(&h), [240.0, 160.0, 200.0]);
    release(&mut h, 254.0, 50.0);
    assert_eq!(h.app().sent, [[250.0, 150.0, 200.0]]);
}

#[test]
fn live_mode_sends_on_every_change() {
    let mut h = start(App {
        live: true,
        ..App::three()
    });
    press(&mut h, 204.0, 50.0);
    for x in [214.0, 224.0, 224.0, 234.0] {
        drag(&mut h, x, 50.0);
    }
    release(&mut h, 234.0, 50.0);
    let want = [
        [210.0, 190.0, 200.0],
        [220.0, 180.0, 200.0],
        [230.0, 170.0, 200.0],
    ];
    assert_eq!(h.app().sent, want);
    assert_eq!(widths(&h), want[2]);
}

#[test]
fn shrinking_the_window_sends_nothing_and_restores() {
    let mut h = start(App::three());
    let before = rects(&h);
    let resized = |width| PlatformEvent::Resized {
        size: Size::new(width, 100.0),
        scale_factor: 1.0,
    };
    h.send(resized(200.0));
    assert_eq!(widths(&h).iter().sum::<f32>(), 184.0);
    h.send(resized(616.0));
    assert_eq!(rects(&h), before);
    assert!(h.app().sent.is_empty());
}

/// Lần kéo bị cắt giữa chừng: cỡ của app hiện lại, và không lần rê hay nhả nào sau đó phát gì.
fn assert_cut(h: &mut Harness<App>, want: &[f32], what: &str) {
    assert_eq!(widths(h), want, "{what}");
    drag(h, 280.0, 50.0);
    release(h, 280.0, 50.0);
    assert_eq!(widths(h), want, "{what}: sau khi nhả");
    assert!(h.app().sent.is_empty(), "{what}: {:?}", h.app().sent);
}

#[test]
fn a_drag_cut_short_restores_the_app_sizes() {
    let dragged = || {
        let mut h = start(App::three());
        press(&mut h, 204.0, 50.0);
        drag(&mut h, 244.0, 50.0);
        assert_eq!(widths(&h), [240.0, 160.0, 200.0]);
        h
    };
    let mut h = dragged();
    h.window_focus(false);
    assert_cut(&mut h, &[200.0; 3], "mất focus cửa sổ");
    let mut h = dragged();
    h.post([Msg::OpenModal]);
    assert_cut(&mut h, &[200.0; 3], "modal mở");
    let mut h = dragged();
    h.post([Msg::Disable]);
    assert_cut(&mut h, &[200.0; 3], "bị vô hiệu");
    let mut h = dragged();
    h.post([Msg::DropLast]);
    assert_cut(&mut h, &[200.0, 408.0], "bớt một ô");
}

/// Hai sự kiện tới trước khung kế tiếp: khung đang hiện còn theo cỡ của lần kéo vừa huỷ.
/// Đổi trục hay đổi khoá khi đang kéo: cây mới mang cỡ của app, lần kéo cũ không tính tiếp trên trục mới.
#[test]
fn turning_or_renaming_the_split_ends_the_drag() {
    for msg in [Msg::Turn, Msg::Rename] {
        let mut h = Harness::new(App::three(), Size::new(616.0, 616.0));
        press(&mut h, 204.0, 50.0);
        drag(&mut h, 244.0, 50.0);
        assert_eq!(widths(&h), [240.0, 160.0, 200.0]);
        let turned = msg == Msg::Turn;
        h.post([msg.clone()]);
        let sizes = |h: &Harness<App>| -> Vec<f32> {
            let side = |r: &Rect| if turned { r.size.height } else { r.size.width };
            kids(h).iter().step_by(2).map(side).collect()
        };
        assert_eq!(sizes(&h), [200.0; 3], "{msg:?}");
        drag(&mut h, 280.0, 90.0);
        release(&mut h, 280.0, 90.0);
        assert_eq!(sizes(&h), [200.0; 3], "{msg:?}: sau khi nhả");
        assert!(h.app().sent.is_empty(), "{msg:?}: {:?}", h.app().sent);
    }
}

/// Cao theo nội dung (`Hug`) với toàn ô `fixed`: tổng không đổi khi kéo, nên nhả ra không gì nhảy (ô `fill` thì chỉ được tính
/// `min`, xem tài liệu của `widgets::split`).
#[test]
fn a_split_sized_by_its_fixed_panes_keeps_what_was_dragged() {
    let app = App {
        axis: SplitAxis::Column,
        hug: true,
        ..App::new(&[(true, 220.0, 48.0), (true, 100.0, 48.0), (true, 60.0, 48.0)])
    };
    let mut h = Harness::new(app, Size::new(300.0, 600.0));
    press(&mut h, 100.0, 224.0);
    drag(&mut h, 100.0, 174.0);
    let held = rects(&h);
    release(&mut h, 100.0, 174.0);
    assert_eq!(h.app().sent, [vec![170.0, 150.0, 60.0]]);
    assert_eq!(rects(&h), held);
}

#[test]
fn a_drag_right_after_a_cancelled_one_starts_from_the_app_sizes() {
    let mut h = start(App::three());
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 244.0, 50.0);
    h.send_before_redraw(PlatformEvent::FocusChanged(false));
    h.send_before_redraw(PlatformEvent::FocusChanged(true));
    h.send_before_redraw(button(ButtonState::Pressed, Point::new(244.0, 50.0)));
    release(&mut h, 254.0, 50.0);
    assert_eq!(h.app().sent, [[210.0, 190.0, 200.0]]);
}

/// ui#74: cỡ đã phát mà app chưa kịp dựng lại không được mất khi thao tác kế tới trước khung.
#[test]
fn a_live_step_released_before_a_frame_is_the_base_of_the_next_key() {
    let mut h = focused(App {
        live: true,
        ..App::three()
    });
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 214.0, 50.0);
    h.send_before_redraw(moved(224.0, 50.0));
    h.send_before_redraw(button(ButtonState::Released, Point::new(224.0, 50.0)));
    h.send(key_down(NamedKey::ArrowRight, false));
    let want = [
        [210.0, 190.0, 200.0],
        [220.0, 180.0, 200.0],
        [236.0, 164.0, 200.0],
    ];
    assert_eq!(h.app().sent, want);
    assert_eq!(widths(&h), want[2]);
}

#[test]
fn a_live_step_released_before_a_frame_is_the_base_of_the_next_drag() {
    let mut h = start(App {
        live: true,
        ..App::three()
    });
    press(&mut h, 204.0, 50.0);
    h.send_before_redraw(moved(205.0, 50.0));
    h.send_before_redraw(button(ButtonState::Released, Point::new(205.0, 50.0)));
    h.send_before_redraw(button(ButtonState::Pressed, Point::new(205.0, 50.0)));
    release(&mut h, 215.0, 50.0);
    let want = [[201.0, 199.0, 200.0], [211.0, 189.0, 200.0]];
    assert_eq!(h.app().sent, want);
    assert_eq!(widths(&h), want[1]);
}

#[test]
fn a_live_drag_cancelled_before_a_frame_keeps_the_sent_sizes() {
    let mut h = start(App {
        live: true,
        ..App::three()
    });
    press(&mut h, 204.0, 50.0);
    h.send_before_redraw(moved(205.0, 50.0));
    h.send_before_redraw(PlatformEvent::FocusChanged(false));
    h.send_before_redraw(PlatformEvent::FocusChanged(true));
    h.send_before_redraw(button(ButtonState::Pressed, Point::new(205.0, 50.0)));
    release(&mut h, 215.0, 50.0);
    let want = [[201.0, 199.0, 200.0], [211.0, 189.0, 200.0]];
    assert_eq!(h.app().sent, want);
    assert_eq!(widths(&h), want[1]);
}

#[test]
fn a_click_between_two_keys_before_a_frame_keeps_the_first_step() {
    let mut h = focused(App::three());
    h.send_before_redraw(key_down(NamedKey::ArrowRight, false));
    h.send_before_redraw(button(ButtonState::Pressed, Point::new(204.0, 50.0)));
    h.send_before_redraw(button(ButtonState::Released, Point::new(204.0, 50.0)));
    h.send(key_down(NamedKey::ArrowRight, false));
    let want = [[216.0, 184.0, 200.0], [232.0, 168.0, 200.0]];
    assert_eq!(h.app().sent, want);
    assert_eq!(widths(&h), want[1]);
}

/// Cuộn nội dung lên `y` dp (dương: xem xuống cuối) bằng con lăn tại `position`.
fn wheel(h: &mut Harness<App>, position: Point, y: f32) {
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: -y },
        position,
    });
}

/// Ba hàng trong một `ScrollView` cuộn được 96 dp; vạch 0 ở 220..228.
fn scrollable_rows(live: bool) -> Harness<App> {
    let app = App {
        axis: SplitAxis::Column,
        hug: true,
        live,
        ..App::new(&[(true, 220.0, 48.0), (true, 100.0, 48.0), (true, 60.0, 48.0)])
    };
    Harness::new(app, Size::new(300.0, 300.0))
}

/// ui#74: cuộn khi đang kéo dời nội dung dưới con trỏ đứng yên; vạch vẫn ở dưới con trỏ.
#[test]
fn the_splitter_stays_under_the_pointer_when_the_wheel_scrolls() {
    let mut h = scrollable_rows(false);
    press(&mut h, 100.0, 224.0);
    drag(&mut h, 100.0, 234.0);
    assert_eq!(kids(&h)[1].origin.y, 230.0);
    wheel(&mut h, Point::new(100.0, 234.0), 30.0);
    assert_eq!(kids(&h)[0].origin.y, -30.0, "đã cuộn");
    assert_eq!(kids(&h)[1].origin.y, 230.0, "vạch theo con trỏ");
    drag(&mut h, 100.0, 224.0);
    assert_eq!(kids(&h)[1].origin.y, 220.0);
    wheel(&mut h, Point::new(100.0, 224.0), -30.0);
    assert_eq!(kids(&h)[0].origin.y, 0.0, "đã cuộn về");
    assert_eq!(kids(&h)[1].origin.y, 220.0);
    wheel(&mut h, Point::new(100.0, 224.0), 20.0);
    release(&mut h, 100.0, 224.0);
    assert_eq!(h.app().sent, [[240.0, 80.0, 60.0]]);
}

#[test]
fn a_live_drag_sends_the_sizes_changed_by_the_wheel() {
    let mut h = scrollable_rows(true);
    press(&mut h, 100.0, 224.0);
    wheel(&mut h, Point::new(100.0, 224.0), 30.0);
    release(&mut h, 100.0, 224.0);
    assert_eq!(h.app().sent, [[250.0, 70.0, 60.0]]);
}

#[test]
fn a_vertical_wheel_does_not_move_a_splitter_between_columns() {
    let app = App {
        hug: true,
        ..App::holding(Content::Input)
    };
    let mut h = Harness::new(app, Size::new(616.0, 20.0));
    press(&mut h, 204.0, 10.0);
    drag(&mut h, 214.0, 10.0);
    wheel(&mut h, Point::new(214.0, 10.0), 5.0);
    assert_eq!(kids(&h)[0].origin.y, -5.0, "đã cuộn");
    assert_eq!(widths(&h), [210.0, 190.0, 200.0]);
}

#[test]
fn a_scrollbar_next_to_a_splitter_still_drags() {
    let mut h = start(App::holding(Content::Scroll));
    let content = |h: &Harness<App>| rects(h)[3].origin.y;
    let top = content(&h);
    press(&mut h, 197.0, 5.0);
    drag(&mut h, 197.0, 40.0);
    release(&mut h, 197.0, 40.0);
    assert!(content(&h) < top, "thanh cuộn kéo được");
    assert_eq!(widths(&h), [200.0; 3]);
    press(&mut h, 204.0, 5.0);
    drag(&mut h, 214.0, 40.0);
    assert_eq!(widths(&h), [210.0, 190.0, 200.0]);
}

#[test]
fn a_canvas_in_a_pane_gets_resized_while_dragging() {
    let mut h = start(App::holding(Content::Canvas));
    assert_eq!(h.app().canvas, [Size::new(200.0, 100.0)]);
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 214.0, 50.0);
    drag(&mut h, 224.0, 50.0);
    let want = [200.0, 210.0, 220.0].map(|width| Size::new(width, 100.0));
    assert_eq!(h.app().canvas, want);
    assert!(h.app().sent.is_empty());
}

#[test]
fn a_virtual_list_fills_a_pane_that_grows() {
    let app = App {
        axis: SplitAxis::Column,
        ..App::holding(Content::Rows)
    };
    let mut h = Harness::new(app, Size::new(100.0, 616.0));
    press(&mut h, 50.0, 204.0);
    drag(&mut h, 50.0, 334.0);
    let pane = kids(&h)[0];
    assert_eq!(pane.size.height, 330.0);
    let rows = h.layout().nodes().iter().filter(|n| n.tag == "list_entry");
    let bottom = rows.map(|n| n.rect.origin.y + n.rect.size.height);
    assert!(bottom.fold(0.0, f32::max) >= 330.0, "hàng phủ hết ô");
}

#[test]
fn pressing_a_splitter_keeps_the_focus() {
    let mut h = start(App::holding(Content::Input));
    let (input, rect) = find(&h, "text_input");
    h.click_at(Point::new(rect.origin.x + 5.0, rect.origin.y + 5.0));
    assert_eq!(h.focused(), Some(input.clone()));
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 214.0, 50.0);
    release(&mut h, 214.0, 50.0);
    assert_eq!(h.focused(), Some(input));
}

#[test]
fn a_splitter_shows_its_cursor_and_stays_pressed_away_from_the_pointer() {
    let mut h = start(App::three());
    drag(&mut h, 204.0, 50.0);
    assert_eq!(h.host().cursor(), CursorIcon::ColResize);
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 2.0, 50.0);
    let (splitter, _) = find(&h, "splitter");
    let state = h.ui_app().runtime().state(&splitter).expect("vạch");
    assert!(state.pressed, "ô ở min nhưng lần kéo vẫn còn");
    assert_eq!(h.host().cursor(), CursorIcon::ColResize);
}

#[test]
fn a_row_splitter_shows_the_row_resize_cursor() {
    let app = App {
        axis: SplitAxis::Column,
        ..App::three()
    };
    let mut h = Harness::new(app, Size::new(100.0, 616.0));
    drag(&mut h, 50.0, 204.0);
    assert_eq!(h.host().cursor(), CursorIcon::RowResize);
    press(&mut h, 50.0, 204.0);
    drag(&mut h, 2.0, 500.0);
    assert_eq!(h.host().cursor(), CursorIcon::RowResize);
    release(&mut h, 2.0, 500.0);
    assert_eq!(h.host().cursor(), CursorIcon::Default);
}

/// S1: cuộn không đổi cỡ canvas, kể cả khi hai mép snap ở scale lẻ làm cỡ dp lệch ở bit cuối.
#[test]
fn scrolling_a_canvas_sends_no_resized() {
    for scale in [1.0, 1.25, 1.5, 1.75] {
        let app = App::holding(Content::ScrolledCanvas);
        let mut h = Harness::builder(app, WINDOW).scale(scale).start();
        assert_eq!(h.app().canvas.len(), 1);
        for _ in 0..12 {
            h.scroll_at(Point::new(150.0, 50.0), -0.37);
        }
        let (_, rect) = find(&h, "canvas");
        assert!(rect.origin.y < 0.0, "đã cuộn");
        assert_eq!(h.app().canvas.len(), 1, "scale {scale}");
    }
}

// ---------------------------------------------------------------------------------------------
// Phím và focus
// ---------------------------------------------------------------------------------------------

/// `app` với focus đặt vào vạch 0 (cửa sổ dọc 616 dp nếu là các hàng).
fn focused(app: App) -> Harness<App> {
    let size = match app.axis {
        SplitAxis::Column => Size::new(100.0, 616.0),
        _ => WINDOW,
    };
    let mut h = Harness::new(app, size);
    h.post([Msg::Focus(0)]);
    assert_eq!(h.focused(), Some(splitter(0)));
    h
}

fn key_down(key: NamedKey, repeat: bool) -> PlatformEvent {
    let modifiers = Modifiers::default();
    PlatformEvent::key(
        InputKey::Named(key),
        ButtonState::Pressed,
        repeat,
        modifiers,
    )
}

#[test]
fn arrows_home_and_end_resize_along_the_axis_only() {
    use NamedKey::{ArrowDown, ArrowLeft, ArrowRight, ArrowUp};
    let axes = [
        (
            SplitAxis::Row,
            [ArrowLeft, ArrowRight],
            [ArrowUp, ArrowDown],
        ),
        (
            SplitAxis::Column,
            [ArrowUp, ArrowDown],
            [ArrowLeft, ArrowRight],
        ),
    ];
    for (axis, [back, forth], across) in axes {
        let mut h = focused(App {
            axis,
            ..App::three()
        });
        for key in across {
            h.key(key);
        }
        assert!(h.app().sent.is_empty(), "{axis:?}: phím của trục kia");
        for key in [forth, back, back, NamedKey::End, NamedKey::Home] {
            h.key(key);
        }
        let want = [
            [216.0, 184.0, 200.0],
            [200.0, 200.0, 200.0],
            [184.0, 216.0, 200.0],
            [352.0, 48.0, 200.0],
            [48.0, 352.0, 200.0],
        ];
        assert_eq!(h.app().sent, want, "{axis:?}");
    }
}

#[test]
fn a_held_arrow_keeps_moving_and_stops_at_the_edge() {
    let mut h = focused(App::three());
    h.send(key_down(NamedKey::ArrowRight, false));
    for _ in 0..20 {
        h.send(key_down(NamedKey::ArrowRight, true));
    }
    let first: Vec<f32> = h.app().sent.iter().map(|sizes| sizes[0]).collect();
    let mut want: Vec<f32> = (1..=9).map(|step| 200.0 + 16.0 * step as f32).collect();
    want.push(352.0);
    assert_eq!(first, want, "tới mép thì thôi phát");
}

#[test]
fn keys_before_a_frame_add_up_across_dividers() {
    let mut h = focused(App::three());
    h.send_before_redraw(key_down(NamedKey::ArrowRight, false));
    h.send_before_redraw(key_down(NamedKey::ArrowRight, true));
    h.send_before_redraw(key_down(NamedKey::Tab, false));
    h.send(key_down(NamedKey::ArrowLeft, false));
    let want = [
        [216.0, 184.0, 200.0],
        [232.0, 168.0, 200.0],
        [232.0, 152.0, 216.0],
    ];
    assert_eq!(h.app().sent, want);
    assert_eq!(widths(&h), want[2]);
}

#[test]
fn keys_with_a_command_modifier_or_during_a_drag_do_nothing() {
    let mut h = focused(App::three());
    let modifiers = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let key = InputKey::Named(NamedKey::ArrowRight);
    h.send(PlatformEvent::key(
        key,
        ButtonState::Pressed,
        false,
        modifiers,
    ));
    assert!(h.app().sent.is_empty(), "Ctrl+→");
    press(&mut h, 204.0, 50.0);
    drag(&mut h, 214.0, 50.0);
    h.key(NamedKey::ArrowRight);
    assert!(h.app().sent.is_empty(), "đang kéo");
    assert_eq!(widths(&h), [210.0, 190.0, 200.0]);
}

/// Cỡ lẻ (601 dp chia ba): sai số `f32` không được thành một lần đổi cỡ.
#[test]
fn fractional_sizes_send_nothing_without_a_change() {
    let size = Size::new(617.0, 100.0);
    let mut h = Harness::new(App::new(&[(false, 1.0, 48.0); 3]), size);
    for x in [204.0, 412.0] {
        press(&mut h, x, 50.0);
        drag(&mut h, x, 50.0);
        release(&mut h, x, 50.0);
    }
    assert!(h.app().sent.is_empty(), "{:?}", h.app().sent);
    h.post([Msg::Focus(1)]);
    h.key(NamedKey::End)
        .key(NamedKey::End)
        .key(NamedKey::ArrowRight);
    assert_eq!(h.app().sent.len(), 1, "{:?}", h.app().sent);
}

#[test]
fn a_focused_splitter_swallows_text() {
    let mut h = focused(App::three());
    h.type_text("a");
    assert_eq!(h.app().leaked, 0);
}

#[test]
fn tab_visits_a_pane_then_its_splitter() {
    let mut h = start(App::holding(Content::Input));
    let (input, _) = find(&h, "text_input");
    for want in [input, splitter(0), splitter(1)] {
        h.key(NamedKey::Tab);
        assert_eq!(h.focused(), Some(want));
    }
    h.press("Ctrl+Shift+F6");
    assert_ne!(
        h.focused(),
        Some(splitter(1)),
        "hợp phím thoát focus vẫn chạy"
    );
}

// ---------------------------------------------------------------------------------------------
// Vùng bấm
// ---------------------------------------------------------------------------------------------

/// Bề dày đòi 8 dp cố định, chiều dài vẫn đòi `min`.
#[test]
fn a_splitter_needs_8_dp_across_and_the_full_target_along() {
    let count = |splitter: f32, height: f32| {
        let app = App {
            splitter,
            ..App::three()
        };
        let h = Harness::new(app, Size::new(616.0, height));
        let ids = h.interactive_ids();
        assert_eq!(ids.len(), 2);
        audit_targets(h.ui_app(), &ids, 24.0).len()
    };
    assert_eq!(count(8.0, 100.0), 0);
    assert_eq!(count(6.0, 100.0), 2, "token nhỏ hơn 8 không nới phép kiểm");
    assert_eq!(count(8.0, 20.0), 2, "vạch ngắn hơn 24 dp");
}
