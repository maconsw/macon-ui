//! Test của U-POPUP: `Popup` (lớp phủ neo): chỗ đặt (dưới neo, lật, kẹp, neo điểm, neo mất), không bị cha của neo cắt, nhấp
//! ngoài và Esc, focus vào và trả về, popup trong modal và trên popup, vẽ (không scrim). Thuần CPU: `FakeHost`,
//! `FixedAdvanceMeasure`.

use macon_ui::components::Element;
use macon_ui::engine::display_list::{DisplayList, Primitive, RectPrimitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::popup::{Anchor, Popup};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};

type El = Element<Msg>;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Open,
    Close,
    CloseNested,
    Press(&'static str),
}

/// Chỗ của nút neo "file".
#[derive(Clone, Copy, PartialEq)]
enum Base {
    /// Ở góc `(x, y)`, cỡ 80 × 32, "under" cách nó 100 dp về bên phải.
    At(f32, f32),
    /// Trong vùng cuộn cao 60 dp, sau một nhãn đệm 20 dp.
    Scrolled,
    /// Không có nút "file".
    Gone,
}

struct Demo {
    base: Base,
    open: bool,
    nested: bool,
    in_modal: bool,
    anchor: Anchor,
    size: (f32, f32),
    match_width: bool,
    dismiss: bool,
    disabled: bool,
    initial: Option<&'static str>,
    msgs: Vec<Msg>,
}

impl Demo {
    fn new() -> Self {
        Self {
            base: Base::At(40.0, 20.0),
            open: true,
            nested: false,
            in_modal: false,
            anchor: Anchor::Widget(Key::new("file")),
            size: (120.0, 90.0),
            match_width: false,
            dismiss: true,
            disabled: false,
            initial: None,
            msgs: Vec::new(),
        }
    }

    fn at(x: f32, y: f32) -> Self {
        Self {
            base: Base::At(x, y),
            ..Self::new()
        }
    }

    fn base(&self) -> El {
        let file = || {
            Element::button("File", Msg::Open)
                .with_key("file")
                .width(Length::Fixed(80.0))
                .height(Length::Fixed(32.0))
        };
        let under = Element::button("Under", Msg::Press("under")).with_key("under");
        let spacer = |h| Element::label("").height(Length::Fixed(h));
        match self.base {
            Base::At(x, y) => Element::row(vec![file(), under])
                .gap(100.0)
                .padding(Insets::new(y, 0.0, 0.0, x)),
            Base::Scrolled => Element::scroll_view(vec![spacer(20.0), file(), spacer(300.0)])
                .height(Length::Fixed(60.0)),
            Base::Gone => Element::row(vec![under]),
        }
        .with_key("base")
    }

    fn popup(&self) -> El {
        let body = Element::column(vec![
            Element::button("One", Msg::Press("one")).with_key("one"),
            Element::button("Two", Msg::Press("two")).with_key("two"),
        ])
        .width(Length::Fixed(self.size.0))
        .height(Length::Fixed(self.size.1))
        .with_key("body");
        let mut popup = Popup::new(self.anchor.clone(), body).match_width(self.match_width);
        if self.dismiss {
            popup = popup.on_dismiss(Msg::Close);
        }
        if let Some(key) = self.initial {
            popup = popup.initial_focus(key);
        }
        Element::popup(popup)
            .disabled(self.disabled)
            .with_key("popup")
    }
}

impl Ui for Demo {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match &msg {
            Msg::Open => self.open = true,
            Msg::Close => self.open = false,
            Msg::CloseNested => self.nested = false,
            Msg::Press(_) => {}
        }
        self.msgs.push(msg);
    }

    fn view(&self) -> El {
        let mut layers = vec![self.base()];
        if self.in_modal {
            let inner = Element::button("Inner", Msg::Open).with_key("file");
            layers.push(Element::modal(Modal::new(inner)).with_key("modal"));
        }
        if self.open {
            layers.push(self.popup());
        }
        if self.nested {
            let leaf = Element::button("Leaf", Msg::Press("leaf")).with_key("leaf");
            let popup =
                Popup::new(Anchor::Widget(Key::new("two")), leaf).on_dismiss(Msg::CloseNested);
            layers.push(Element::popup(popup).with_key("nested"));
        }
        Element::stack(layers)
    }

    fn theme(&self) -> Theme {
        Theme::light()
    }
}

fn id<const N: usize>(keys: [&str; N]) -> WidgetId {
    WidgetId::from_keys(keys)
}

fn start(demo: Demo) -> Harness<Demo> {
    Harness::new(demo, VIEWPORT)
}

fn rect_of<const N: usize>(h: &Harness<Demo>, keys: [&str; N]) -> Rect {
    h.rect_of(&id(keys)).expect("widget có trong layout")
}

/// Rect của nội dung popup sau khi dựng `demo`.
fn body(demo: Demo) -> Rect {
    rect_of(&start(demo), ["popup", "body"])
}

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn gap() -> f32 {
    Theme::light().spacing.xs
}

fn centred(w: f32, h: f32) -> Rect {
    rect(
        (VIEWPORT.width - w) / 2.0,
        (VIEWPORT.height - h) / 2.0,
        w,
        h,
    )
}

fn flat(list: &DisplayList, out: &mut Vec<Primitive>) {
    for p in list.iter() {
        match p {
            Primitive::Clip(group) => flat(group.content(), out),
            other => out.push(other.clone()),
        }
    }
}

fn rects(list: &DisplayList) -> Vec<RectPrimitive> {
    let mut all = Vec::new();
    flat(list, &mut all);
    all.into_iter()
        .filter_map(|p| match p {
            Primitive::Rect(r) => Some(r),
            _ => None,
        })
        .collect()
}

// ---- Chỗ đặt ----

#[test]
fn the_popup_opens_below_its_anchor_and_aligns_with_its_left_edge() {
    let at = body(Demo::at(40.0, 20.0));
    assert_eq!(at, rect(40.0, 20.0 + 32.0 + gap(), 120.0, 90.0));
}

#[test]
fn without_room_below_the_popup_flips_above() {
    let at = body(Demo::at(40.0, 220.0));
    assert_eq!(at, rect(40.0, 220.0 - gap() - 90.0, 120.0, 90.0));
}

#[test]
fn a_popup_that_exactly_fits_below_does_not_flip() {
    let y = VIEWPORT.height - 90.0 - gap() - 32.0;
    assert_eq!(body(Demo::at(40.0, y)).origin.y, VIEWPORT.height - 90.0);
    let flipped = body(Demo::at(40.0, y + 1.0));
    assert_eq!(flipped.origin.y, y + 1.0 - gap() - 90.0);
}

#[test]
fn without_room_on_either_side_the_popup_stays_below_and_is_clamped() {
    let mut demo = Demo::at(40.0, 130.0);
    demo.size = (120.0, 200.0);
    assert_eq!(body(demo), rect(40.0, 100.0, 120.0, 200.0));
}

#[test]
fn the_popup_is_clamped_at_the_right_and_left_edges() {
    assert_eq!(body(Demo::at(350.0, 20.0)).origin.x, 280.0);
    let mut demo = Demo::new();
    demo.anchor = Anchor::Point(Point::new(-50.0, 20.0));
    assert_eq!(body(demo).origin.x, 0.0);
}

#[test]
fn content_is_never_larger_than_the_window() {
    let mut demo = Demo::new();
    demo.size = (1000.0, 1000.0);
    assert_eq!(body(demo), rect(0.0, 0.0, 400.0, 300.0));
}

#[test]
fn a_point_anchor_puts_the_corner_at_the_point_and_flips_too() {
    let at = |x, y| {
        let mut demo = Demo::new();
        demo.anchor = Anchor::Point(Point::new(x, y));
        body(demo)
    };
    assert_eq!(at(60.0, 70.0), rect(60.0, 70.0, 120.0, 90.0));
    assert_eq!(at(60.0, 280.0), rect(60.0, 190.0, 120.0, 90.0));
}

#[test]
fn a_missing_anchor_puts_the_popup_in_the_middle() {
    let mut gone = Demo::new();
    gone.base = Base::Gone;
    assert_eq!(body(gone), centred(120.0, 90.0));
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut demo = Demo::new();
        demo.anchor = Anchor::Point(Point::new(bad, 10.0));
        assert_eq!(body(demo), centred(120.0, 90.0), "{bad}");
    }
}

#[test]
fn an_anchor_that_disappears_does_not_dismiss() {
    let mut h = start(Demo::new());
    h.app_mut().base = Base::Gone;
    h.post([Msg::Press("rebuild")]);
    assert_eq!(rect_of(&h, ["popup", "body"]), centred(120.0, 90.0));
    assert!(!h.app().msgs.contains(&Msg::Close));
}

#[test]
fn a_huge_point_anchor_still_lays_out_to_finite_rects() {
    let mut demo = Demo::new();
    demo.anchor = Anchor::Point(Point::new(f32::MAX, f32::MAX));
    assert_eq!(body(demo), rect(280.0, 210.0, 120.0, 90.0));
}

#[test]
fn match_width_widens_the_content_but_never_narrows_it() {
    let width = |content, yes| {
        let mut demo = Demo::new();
        demo.size.0 = content;
        demo.match_width = yes;
        body(demo).size.width
    };
    assert_eq!(width(50.0, false), 50.0);
    assert_eq!(width(50.0, true), 80.0);
    assert_eq!(width(120.0, true), 120.0);
}

#[test]
fn the_popup_follows_a_scrolled_anchor_and_is_not_clipped_by_its_scroll_view() {
    let mut demo = Demo::new();
    demo.base = Base::Scrolled;
    demo.open = false;
    let mut h = start(demo);
    h.scroll_at(Point::new(10.0, 10.0), -0.25);
    h.post([Msg::Open]);
    let anchor = rect_of(&h, ["base", "file"]);
    assert!(anchor.origin.y < 20.0, "đã cuộn: {anchor:?}");
    let node = h
        .layout()
        .get(&id(["popup", "body"]))
        .expect("nội dung")
        .clone();
    assert_eq!(node.rect.origin.y, anchor.origin.y + 32.0 + gap());
    assert!(
        node.rect.origin.y + node.rect.size.height > 60.0,
        "vượt đáy vùng cuộn"
    );
    assert_eq!(node.clip, None);
}

#[test]
fn resizing_the_window_places_the_popup_again() {
    let mut h = start(Demo::at(40.0, 100.0));
    assert_eq!(rect_of(&h, ["popup", "body"]).origin.y, 132.0 + gap());
    h.send(PlatformEvent::Resized {
        size: Size::new(400.0, 160.0),
        scale_factor: 1.0,
    });
    assert_eq!(
        rect_of(&h, ["popup", "body"]).origin.y,
        100.0 - gap() - 90.0
    );
}

#[test]
fn rects_stay_on_the_pixel_grid_at_a_fractional_scale() {
    for scale in [1.25f32, 1.5, 1.75] {
        let h = Harness::builder(Demo::at(41.3, 20.7), VIEWPORT)
            .scale(scale)
            .start();
        for keys in [vec!["popup", "body"], vec!["popup", "body", "two"]] {
            let r = h.rect_of(&WidgetId::from_keys(keys)).expect("có");
            for edge in [r.origin.x, r.origin.y, r.origin.y + r.size.height] {
                let px = edge * scale;
                assert!((px - px.round()).abs() < 1e-3, "{edge} ở scale {scale}");
            }
        }
    }
}

// ---- Đóng ----

#[test]
fn clicking_outside_dismisses_once_and_the_widget_below_gets_nothing() {
    let mut h = start(Demo::new());
    h.click(&id(["base", "under"]));
    assert_eq!(h.app().msgs, [Msg::Close]);
}

#[test]
fn clicking_the_opener_again_only_closes() {
    let mut h = start(Demo::new());
    h.click(&id(["base", "file"]));
    assert_eq!(h.app().msgs, [Msg::Close]);
    assert!(!h.app().open);
}

#[test]
fn clicking_blank_space_inside_does_nothing_and_a_button_inside_works() {
    let mut h = start(Demo::new());
    let r = rect_of(&h, ["popup", "body"]);
    h.click_at(Point::new(
        r.origin.x + r.size.width - 2.0,
        r.origin.y + r.size.height - 2.0,
    ));
    assert!(h.app().msgs.is_empty());
    h.click(&id(["popup", "body", "one"]));
    assert_eq!(h.app().msgs, [Msg::Press("one")]);
}

#[test]
fn escape_dismisses() {
    let mut h = start(Demo::new());
    h.press("Escape");
    assert_eq!(h.app().msgs, [Msg::Close]);
}

#[test]
fn without_on_dismiss_or_when_disabled_the_popup_still_blocks() {
    for disabled in [false, true] {
        let mut demo = Demo::new();
        demo.dismiss = disabled;
        demo.disabled = disabled;
        let mut h = start(demo);
        h.click(&id(["base", "under"]));
        h.press("Escape");
        assert!(h.app().msgs.is_empty(), "disabled = {disabled}");
    }
}

#[test]
fn the_wheel_outside_does_not_scroll_what_is_below() {
    let mut demo = Demo::new();
    demo.base = Base::Scrolled;
    let mut h = start(demo);
    let before = rect_of(&h, ["base", "file"]);
    h.scroll_at(Point::new(300.0, 10.0), -2.0);
    assert_eq!(rect_of(&h, ["base", "file"]), before);
}

// ---- Focus ----

#[test]
fn focus_enters_the_popup_cycles_inside_and_returns_to_the_opener() {
    let mut demo = Demo::new();
    demo.open = false;
    let mut h = start(demo);
    h.click(&id(["base", "file"]));
    assert_eq!(h.focused(), Some(id(["popup", "body", "one"])));
    h.press("Tab");
    assert_eq!(h.focused(), Some(id(["popup", "body", "two"])));
    h.press("Tab");
    assert_eq!(h.focused(), Some(id(["popup", "body", "one"])));
    h.press("Escape");
    assert_eq!(h.focused(), Some(id(["base", "file"])));
}

#[test]
fn initial_focus_picks_the_widget_with_that_key() {
    let mut demo = Demo::new();
    demo.initial = Some("two");
    assert_eq!(start(demo).focused(), Some(id(["popup", "body", "two"])));
}

#[test]
fn a_popup_element_is_never_focusable() {
    let popup = Popup::new(Anchor::Widget(Key::new("a")), Element::label("x"));
    let mut h = Harness::new(Bare(Element::popup(popup).focusable(true)), VIEWPORT);
    assert_eq!(h.focused(), None);
    h.press("Tab");
    assert_eq!(h.focused(), None);
}

struct Bare(El);

impl Ui for Bare {
    type Msg = Msg;
    fn update(&mut self, _: Msg) {}
    fn view(&self) -> El {
        Element::stack(vec![self.0.clone()])
    }
}

// ---- Chồng tầng ----

#[test]
fn a_popup_in_a_modal_anchors_to_the_modal_and_closes_before_it() {
    let mut demo = Demo::new();
    demo.in_modal = true;
    demo.open = false;
    let mut h = start(demo);
    h.click(&id(["modal", "file"]));
    let anchor = rect_of(&h, ["modal", "file"]);
    let content = rect_of(&h, ["popup", "body"]);
    assert_eq!(content.origin.x, anchor.origin.x, "neo trong modal thắng");
    assert_eq!(h.focused(), Some(id(["popup", "body", "one"])));
    h.press("Escape");
    assert_eq!(h.focused(), Some(id(["modal", "file"])));
    assert_eq!(h.app().msgs, [Msg::Open, Msg::Close]);
}

#[test]
fn nested_popups_close_one_at_a_time() {
    let mut demo = Demo::new();
    demo.nested = true;
    let mut h = start(demo);
    assert_eq!(h.focused(), Some(id(["nested", "leaf"])));
    let anchor = rect_of(&h, ["popup", "body", "two"]);
    let leaf = rect_of(&h, ["nested", "leaf"]);
    assert_eq!(leaf.origin.x, anchor.origin.x);
    assert_eq!(
        leaf.origin.y,
        anchor.origin.y + anchor.size.height + gap(),
        "neo vào widget của popup bên dưới, đã dời"
    );
    h.press("Escape");
    assert_eq!(h.app().msgs, [Msg::CloseNested]);
    h.click_at(Point::new(390.0, 290.0));
    assert_eq!(h.app().msgs, [Msg::CloseNested, Msg::Close]);
}

// ---- Vẽ ----

#[test]
fn the_popup_draws_a_medium_radius_frame_and_no_scrim() {
    let theme = Theme::light();
    let mut h = start(Demo::new());
    let content = rect_of(&h, ["popup", "body"]);
    let all = rects(h.render());
    let whole: Vec<_> = all
        .iter()
        .filter(|r| r.rect.size.width >= VIEWPORT.width && r.rect.size.height >= VIEWPORT.height)
        .collect();
    assert_eq!(whole.len(), 1, "chỉ nền cửa sổ, không scrim: {whole:?}");
    let expected = RectPrimitive::new(content, theme.colors.surface)
        .rounded(theme.radius.medium)
        .bordered(theme.controls.outline_width, theme.colors.outline);
    assert!(all.contains(&expected), "thiếu {expected:?} trong {all:#?}");
}
