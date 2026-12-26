//! Test của vòng focus sát mép vùng cuộn (#151): vòng của phần tử nằm sát mép vùng clip được vẽ lùi vào trong ở đúng cạnh đó, không
//! bị cắt, không đè lên thanh cuộn; cạnh mà chính phần tử đã cuộn khuất thì vẫn để hở. Layout không đổi. Thuần CPU: `FakeHost`.

use macon_ui::app::UiCx;
use macon_ui::components::{Element, SurfaceRole, Tone};
use macon_ui::engine::display_list::{ClipShape, DisplayList, Primitive, RectPrimitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::ScrollDelta;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::canvas::Canvas;
use macon_ui::widgets::checkbox::{CheckState, Checkbox};
use macon_ui::widgets::radio::RadioGroup;
use macon_ui::widgets::slider::Slider;
use macon_ui::widgets::split::{Pane, SplitPane};
use macon_ui::widgets::switch::Switch;
use macon_ui::widgets::tabs::{Tab, TabBar};
use macon_ui::widgets::text_area::TextArea;
use macon_ui::widgets::text_input::TextInput;

type El = Element<WidgetId>;
/// Hàm dựng một phần tử.
type Build = fn() -> El;

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};

/// Màn hình cố định; thông điệp là phần tử cần focus.
struct Screen(Box<dyn Fn() -> El>);

impl Ui for Screen {
    type Msg = WidgetId;

    fn update(&mut self, _msg: WidgetId) {}

    fn on_message(&mut self, msg: WidgetId, cx: &mut UiCx<'_>) {
        cx.focus(&msg);
    }

    fn view(&self) -> El {
        (self.0)()
    }
}

fn started(scale: f32, view: impl Fn() -> El + 'static) -> Harness<Screen> {
    Harness::builder(Screen(Box::new(view)), VIEWPORT)
        .scale(scale)
        .start()
}

fn id<const N: usize>(keys: [&str; N]) -> WidgetId {
    WidgetId::from_keys(keys)
}

/// Viền màu vòng focus đã vẽ cuối cùng, cùng clip của nó.
fn ring_in(list: &DisplayList, clip: Option<Rect>) -> Option<(RectPrimitive, Option<Rect>)> {
    let colour = Theme::light().colors.focus_ring;
    let mut found = None;
    for p in list.iter() {
        let here = match p {
            Primitive::Clip(group) => match group.shape() {
                ClipShape::Rect(r) => ring_in(group.content(), Some(*r)),
                _ => None,
            },
            Primitive::Rect(r) if r.border.as_ref().is_some_and(|b| b.color == colour) => {
                Some((r.clone(), clip))
            }
            _ => None,
        };
        found = here.or(found);
    }
    found
}

fn ring(h: &Harness<Screen>) -> Option<(RectPrimitive, Option<Rect>)> {
    ring_in(h.presented().expect("đã present"), None)
}

/// Bốn mép (trái, trên, phải, dưới).
fn edges(r: Rect) -> [f32; 4] {
    [
        r.origin.x,
        r.origin.y,
        r.origin.x + r.size.width,
        r.origin.y + r.size.height,
    ]
}

fn focused_edges(h: &mut Harness<Screen>, target: &WidgetId) -> [f32; 4] {
    h.post([target.clone()]);
    assert_eq!(h.focused().as_ref(), Some(target));
    edges(
        ring(h)
            .unwrap_or_else(|| panic!("{target}: không có vòng"))
            .0
            .rect,
    )
}

fn near(a: [f32; 4], b: [f32; 4], what: &str) {
    for (x, y) in a.iter().zip(b) {
        assert!((x - y).abs() < 0.01, "{what}: {a:?} khác {b:?}");
    }
}

/// Vùng cuộn 200x100 ở (20, 20), khoá `s`.
fn view_of(children: Vec<El>) -> El {
    Element::column(vec![
        Element::scroll_view(children)
            .width(Length::Fixed(200.0))
            .height(Length::Fixed(100.0))
            .with_key("s"),
    ])
    .padding(Insets::all(20.0))
}

const VIEW: [f32; 4] = [20.0, 20.0, 220.0, 120.0];

fn none() -> WidgetId {
    WidgetId::root()
}

/// Mọi loại phần tử nhận focus có vòng quanh rect.
fn kinds() -> Vec<(&'static str, Build)> {
    vec![
        ("button", || Element::button("b", none())),
        ("text_input", || {
            Element::text_input(TextInput::new("t", |_| none()))
        }),
        ("text_area", || {
            Element::text_area(TextArea::new("t", |_| none())).height(Length::Fixed(40.0))
        }),
        ("checkbox", || {
            Element::checkbox(Checkbox::new("c", CheckState::Checked, none()))
        }),
        ("switch", || Element::switch(Switch::new("s", true, none()))),
        ("slider", || Element::slider(Slider::new(0.5, |_| none()))),
        ("tab_bar", || {
            Element::tab_bar(TabBar::new(vec![Tab::new("a", "a", none())]).selected("a"))
        }),
        ("panel", || {
            Element::panel(vec![])
                .height(Length::Fixed(40.0))
                .focusable(true)
        }),
        ("canvas", || {
            Element::canvas(Canvas::new(|_| DisplayList::new()).on_event(|_| None))
                .height(Length::Fixed(40.0))
                .focusable(true)
        }),
        ("scroll_view", || {
            Element::scroll_view(vec![Element::label("x")])
                .height(Length::Fixed(40.0))
                .focusable(true)
        }),
    ]
}

#[test]
fn the_ring_of_every_kind_flush_with_the_edge_is_drawn_inside() {
    for (name, kind) in kinds() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let mut h = started(scale, move || {
                view_of(vec![kind().width(Length::Fill(1.0)).with_key("w")])
            });
            let w = id(["s", "w"]);
            let rect = edges(h.rect_of(&w).unwrap());
            let got = focused_edges(&mut h, &w);
            let bottom = rect[3] + 2.0;
            let what = format!("{name}, tỉ lệ {scale}");
            near(
                [got[0], got[1], got[2], 0.0],
                [VIEW[0], VIEW[1], VIEW[2], 0.0],
                &what,
            );
            assert!(
                (got[3] - bottom).abs() <= 0.5 / scale + 0.01,
                "{what}: {got:?}"
            );
            assert_eq!(edges(h.rect_of(&w).unwrap()), rect, "{what}: layout đổi");
        }
    }
}

#[test]
fn the_bottom_edge_is_pulled_in_too() {
    let mut h = started(1.0, || {
        view_of(vec![
            Element::button("b", none())
                .height(Length::Fixed(100.0))
                .with_key("w"),
        ])
    });
    let got = focused_edges(&mut h, &id(["s", "w"]));
    assert_eq!((got[1], got[3]), (VIEW[1], VIEW[3]));
}

#[test]
fn a_ring_with_room_stays_outside_and_one_with_little_room_uses_it() {
    for (padding, offset) in [(8.0, 6.0), (2.0, 0.0), (1.0, 0.0)] {
        let mut h = started(1.0, move || {
            view_of(vec![
                Element::column(vec![
                    Element::button("b", none())
                        .width(Length::Fill(1.0))
                        .with_key("w"),
                ])
                .width(Length::Fill(1.0))
                .padding(Insets::all(padding))
                .with_key("c"),
            ])
        });
        let got = focused_edges(&mut h, &id(["s", "c", "w"]));
        near(
            [got[0], got[1], got[2], 0.0],
            [VIEW[0] + offset, VIEW[1] + offset, VIEW[2] - offset, 0.0],
            &format!("lề {padding}"),
        );
    }
}

#[test]
fn a_ring_pulled_in_follows_the_corners_of_the_widget() {
    let radius = Theme::light().radius.small;
    for (padding, expected) in [(0.0, radius), (8.0, radius + 2.0)] {
        let mut h = started(1.0, move || {
            view_of(vec![
                Element::column(vec![Element::button("b", none()).with_key("w")])
                    .padding(Insets::all(padding))
                    .with_key("c"),
            ])
        });
        focused_edges(&mut h, &id(["s", "c", "w"]));
        assert_eq!(ring(&h).unwrap().0.corner_radius, expected);
    }
}

/// Mười nút cao 32 trong vùng cuộn cao 100: có thanh cuộn.
fn long() -> El {
    let rows = (0..10).map(|i| {
        Element::button("b", none())
            .width(Length::Fill(1.0))
            .height(Length::Fixed(32.0))
            .with_key(format!("r{i}"))
    });
    view_of(rows.collect())
}

fn wheel(h: &mut Harness<Screen>, dy: f32) {
    h.send(PlatformEvent::Scroll {
        delta: ScrollDelta::Points { x: 0.0, y: -dy },
        position: Point::new(100.0, 60.0),
    });
}

#[test]
fn the_ring_never_covers_the_scroll_bar() {
    let mut h = started(1.0, long);
    let scroll = h.layout().get(&id(["s"])).unwrap().scroll.unwrap();
    assert!(scroll.thumb.is_some());
    let got = focused_edges(&mut h, &id(["s", "r1"]));
    assert_eq!(got[0], VIEW[0]);
    assert_eq!(got[2], scroll.track.origin.x);
}

#[test]
fn the_ring_keeps_clear_of_the_scroll_bar_of_a_distant_ancestor() {
    let mut h = started(1.0, || {
        let button = Element::button("b", none()).width(Length::Fill(1.0));
        view_of(vec![
            Element::column(vec![button.with_key("w")])
                .width(Length::Fill(1.0))
                .with_key("c"),
            Element::panel(vec![]).height(Length::Fixed(400.0)),
        ])
    });
    let track = h.layout().get(&id(["s"])).unwrap().scroll.unwrap().track;
    let got = focused_edges(&mut h, &id(["s", "c", "w"]));
    assert_eq!(got[2], track.origin.x);
}

#[test]
fn the_ring_never_covers_a_horizontal_scroll_bar() {
    let mut h = started(1.0, || {
        let cells = (0..10).map(|i| {
            Element::button("b", none())
                .width(Length::Fixed(80.0))
                .height(Length::Fixed(60.0))
                .with_key(format!("c{i}"))
        });
        Element::column(vec![
            Element::scroll_row(cells.collect())
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(60.0))
                .with_key("s"),
        ])
        .padding(Insets::all(20.0))
    });
    let scroll = h.layout().get(&id(["s"])).unwrap().scroll.unwrap();
    assert!(scroll.thumb.is_some());
    let got = focused_edges(&mut h, &id(["s", "c1"]));
    assert_eq!((got[1], got[3]), (20.0, scroll.track.origin.y));
}

#[test]
fn a_flush_scroll_view_keeps_its_own_scroll_bar_clear() {
    let mut h = started(1.0, || {
        let tall = Element::panel(vec![]).height(Length::Fixed(400.0));
        view_of(vec![
            Element::scroll_view(vec![tall])
                .width(Length::Fill(1.0))
                .height(Length::Fixed(80.0))
                .focusable(true)
                .with_key("w"),
        ])
    });
    let w = id(["s", "w"]);
    let track = h.layout().get(&w).unwrap().scroll.unwrap().track;
    assert_eq!(focused_edges(&mut h, &w)[2], track.origin.x);
}

#[test]
fn an_edge_scrolled_out_of_view_stays_open() {
    let mut h = started(1.0, long);
    focused_edges(&mut h, &id(["s", "r0"]));
    wheel(&mut h, 10.0);
    let (ring, clip) = ring(&h).expect("còn thấy một phần");
    let row = edges(h.rect_of(&id(["s", "r0"])).unwrap());
    let got = edges(ring.rect);
    assert_eq!(row[1], VIEW[1] - 10.0);
    assert_eq!(got[1], row[1] - 2.0, "cạnh trên nằm ngoài vùng clip");
    assert_eq!(got[0], VIEW[0], "cạnh trái vẫn lùi vào");
    assert_eq!(clip.map(edges), Some(VIEW));
}

#[test]
fn a_bottom_edge_scrolled_out_of_view_stays_open_too() {
    let mut h = started(1.0, long);
    let r3 = id(["s", "r3"]);
    focused_edges(&mut h, &r3);
    wheel(&mut h, -400.0);
    let row = edges(h.rect_of(&r3).unwrap());
    assert_eq!((row[1], row[3]), (116.0, 148.0), "hàng bị mép dưới cắt");
    let got = edges(ring(&h).expect("còn thấy một phần").0.rect);
    assert_eq!((got[1], got[3]), (114.0, 150.0));
}

#[test]
fn a_widget_scrolled_out_of_view_has_no_ring() {
    let mut h = started(1.0, long);
    focused_edges(&mut h, &id(["s", "r0"]));
    // Hàng khuất vừa đúng: mép dưới của nó trùng mép vùng nhìn.
    wheel(&mut h, 32.0);
    assert_eq!(h.focused(), Some(id(["s", "r0"])));
    assert!(ring(&h).is_none());
}

#[test]
fn the_ring_of_a_radio_group_follows_the_same_rules() {
    let view = || {
        let tail = Element::panel(vec![]).height(Length::Fixed(400.0));
        let group = RadioGroup::new(["x", "y", "z"], Some(0), |_| none());
        view_of(vec![
            Element::radio_group(group)
                .width(Length::Fill(1.0))
                .with_key("g"),
            tail,
        ])
    };
    let mut h = started(1.0, view);
    let got = focused_edges(&mut h, &id(["s", "g"]));
    assert_eq!((got[0], got[1]), (VIEW[0], VIEW[1]));
    // Mục đang chọn vừa khuất, nhóm còn thấy.
    let group = h
        .layout()
        .nodes()
        .iter()
        .position(|n| n.tag == "radio_group")
        .unwrap();
    let option = h.layout().nodes()[group + 1].rect;
    wheel(&mut h, option.size.height);
    assert!(ring(&h).is_none(), "{:?}", ring(&h));
}

#[test]
fn nested_scroll_areas_pull_the_ring_in_at_the_edge_that_cuts() {
    let mut h = started(1.0, || {
        view_of(vec![
            Element::scroll_view(vec![
                Element::button("b", none())
                    .width(Length::Fill(1.0))
                    .height(Length::Fixed(60.0))
                    .with_key("w"),
            ])
            .width(Length::Fixed(120.0))
            .height(Length::Fixed(60.0))
            .with_key("inner"),
            Element::panel(vec![]).height(Length::Fixed(400.0)),
        ])
    });
    let w = id(["s", "inner", "w"]);
    let got = focused_edges(&mut h, &w);
    assert_eq!(got, [20.0, 20.0, 140.0, 80.0]);
    // Vùng ngoài cuộn: cạnh trên khuất, ba cạnh kia vẫn ở mép vùng trong.
    wheel(&mut h, 20.0);
    let got = edges(ring(&h).unwrap().0.rect);
    assert_eq!(got, [20.0, -2.0, 140.0, 60.0]);
}

/// Cạnh phải đã cuộn khuất theo vùng ngang vẫn để hở dù vùng dọc bên ngoài có thanh cuộn ở đúng mép đó; vòng không đè lên thanh.
#[test]
fn an_edge_cut_by_a_scroll_row_stays_open_beside_the_scroll_bar_of_the_outer_view() {
    let mut h = started(1.0, || {
        let wide = Element::button("b", none())
            .width(Length::Fixed(300.0))
            .height(Length::Fixed(30.0));
        view_of(vec![
            Element::scroll_row(vec![wide.with_key("w")])
                .width(Length::Fill(1.0))
                .height(Length::Fixed(60.0))
                .with_key("inner"),
            Element::panel(vec![]).height(Length::Fixed(400.0)),
        ])
    });
    let outer = h.layout().get(&id(["s"])).unwrap().scroll.unwrap();
    assert!(outer.thumb.is_some());
    let w = id(["s", "inner", "w"]);
    let got = focused_edges(&mut h, &w);
    assert_eq!(edges(h.rect_of(&w).unwrap())[2], 320.0, "cạnh phải bị cắt");
    assert_eq!((got[0], got[1], got[2]), (VIEW[0], VIEW[1], 322.0));
    let clip = edges(ring(&h).unwrap().1.expect("có clip"));
    assert_eq!(clip, [VIEW[0], VIEW[1], outer.track.origin.x, 80.0]);
}

/// Như trên, đổi trục: vùng dọc nằm trong vùng ngang có thanh cuộn.
#[test]
fn an_edge_cut_by_a_scroll_view_stays_open_beside_the_scroll_bar_of_the_outer_row() {
    let mut h = started(1.0, || {
        let tall = Element::button("b", none())
            .width(Length::Fixed(60.0))
            .height(Length::Fixed(200.0));
        let inner = Element::scroll_view(vec![tall.with_key("w")])
            .width(Length::Fixed(120.0))
            .height(Length::Fixed(100.0))
            .with_key("inner");
        let tail = Element::panel(vec![]).width(Length::Fixed(400.0));
        Element::column(vec![
            Element::scroll_row(vec![inner, tail])
                .width(Length::Fixed(200.0))
                .height(Length::Fixed(100.0))
                .with_key("s"),
        ])
        .padding(Insets::all(20.0))
    });
    let outer = h.layout().get(&id(["s"])).unwrap().scroll.unwrap();
    assert!(outer.thumb.is_some());
    let w = id(["s", "inner", "w"]);
    let got = focused_edges(&mut h, &w);
    assert_eq!(edges(h.rect_of(&w).unwrap())[3], 220.0, "cạnh dưới bị cắt");
    assert_eq!((got[1], got[3]), (VIEW[1], 222.0));
    let clip = edges(ring(&h).unwrap().1.expect("có clip"));
    assert_eq!(clip[3], outer.track.origin.y);
}

#[test]
fn a_widget_inside_the_content_of_a_split_pane_has_a_whole_ring() {
    let mut h = started(1.0, || {
        let button = || Element::column(vec![Element::button("b", none()).fill()]);
        Element::split_pane(SplitPane::row(
            vec![
                Pane::fixed(button().with_key("l"), 100.0),
                Pane::fill(button().with_key("r"), 1.0),
            ],
            |_| none(),
        ))
        .width(Length::Fixed(300.0))
        .height(Length::Fixed(100.0))
    });
    let left = h
        .layout()
        .nodes()
        .iter()
        .find(|n| n.tag == "button")
        .unwrap()
        .clone();
    let got = focused_edges(&mut h, &left.id);
    assert_eq!(got, edges(left.rect));
}

#[test]
fn a_ring_pulled_in_over_the_primary_colour_gets_a_contrasting_line() {
    let line = Theme::light().colors.on_primary;
    let filled: [Build; 2] = [
        || Element::button("b", none()).tone(Tone::Primary),
        || {
            Element::panel(vec![])
                .height(Length::Fixed(40.0))
                .surface(SurfaceRole::Primary)
                .focusable(true)
        },
    ];
    let lines = |h: &Harness<Screen>| {
        let mut out = Vec::new();
        let mut lists = vec![h.presented().unwrap()];
        while let Some(list) = lists.pop() {
            for p in list.iter() {
                match p {
                    Primitive::Clip(group) => lists.push(group.content()),
                    Primitive::Rect(r) if r.border.as_ref().is_some_and(|b| b.color == line) => {
                        out.push(edges(r.rect));
                    }
                    _ => {}
                }
            }
        }
        out
    };
    for kind in filled {
        for (padding, count) in [(0.0, 1), (8.0, 0)] {
            let mut h = started(1.0, move || {
                view_of(vec![
                    Element::column(vec![kind().width(Length::Fixed(90.0)).with_key("w")])
                        .padding(Insets::all(padding))
                        .with_key("c"),
                ])
            });
            let got = focused_edges(&mut h, &id(["s", "c", "w"]));
            let found = lines(&h);
            assert_eq!(found.len(), count, "lề {padding}");
            if let Some(inner) = found.first() {
                assert_eq!(inner[0], got[0] + 2.0, "sát mép trong của vòng");
                assert_eq!(inner[1], got[1] + 2.0);
            }
        }
    }
}
