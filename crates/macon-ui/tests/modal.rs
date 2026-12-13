//! Test của U-OVERLAY: `Modal` (lớp phủ bẫy focus): layout, vẽ (scrim, khung), chặn lớp dưới, phạm vi focus, mở và
//! đóng (focus vào, trả về), Esc, hai modal chồng nhau, golden hộp xác nhận và bảng lệnh (sáng/tối), audit tương
//! phản/cỡ chữ/vùng bấm. Thuần CPU: `FakeHost`, `FixedAdvanceMeasure`, không font, không GPU.
//!
//! Golden ở `tests/golden/modal/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`.
//!
//! Bench `#[ignore] modal_bench` in thời gian (không đặt ngưỡng):
//! `cargo test --release -p macon-ui --test modal -- --ignored --nocapture`.

use std::path::PathBuf;
use std::time::Instant;

use macon_ui::app::UiCx;
use macon_ui::components::{Element, KeyCapture, SurfaceRole, Tone};
use macon_ui::engine::display_list::{DisplayList, Primitive, RectPrimitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::{Ui, resolve_ids};
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{
    Harness, assert_golden, audit_targets, audit_text_sizes, dump_display_list,
};
use macon_ui::themes::Theme;
use macon_ui::widgets::modal::{Modal, Placement};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 300.0,
};

type El = Element<Msg>;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Open,
    OpenB,
    Close,
    CloseB,
    CloseAndDropCanvas,
    /// Mở modal và, trong cùng thông điệp, xin focus nút `ok` của nó (chưa có trong cây).
    OpenFocusOk,
    Noop,
    Press(&'static str),
    FocusUnder,
}

/// Nội dung của modal A.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Content {
    /// Hộp xác nhận: tiêu đề, hai nút `cancel` rồi `ok`.
    Confirm,
    /// Bảng lệnh (giả): hàng tìm kiếm và danh sách nhãn; không có widget focus được.
    Palette,
    /// Một widget "terminal" (focus được, giữ mọi phím) rồi nút `ok`.
    Terminal,
    /// Hai nút `ok` trong cùng modal: một sâu hơn nhưng đứng trước trong cây (`left/ok`), một nông hơn đứng sau
    /// (`body/ok`).
    NestedOk,
    /// Hai nhánh cùng độ sâu đều có nút `ok`: `left` (sau nút `cancel`) rồi `right`.
    TwoBranchesOk,
}

struct Demo {
    dark: bool,
    open: bool,
    open_b: bool,
    show_canvas: bool,
    /// `view` trả cây trùng khóa (dựng khung lỗi).
    broken: bool,
    /// Thay modal A bằng một `Panel` cùng khóa (đổi loại tại cùng id).
    dialog_as_panel: bool,
    content: Content,
    initial: Option<&'static str>,
    /// Nền có thêm nút `ok` (`main/ok`), đứng trước modal trong cây.
    base_ok: bool,
    /// Modal B có nút `ok` và `initial_focus("ok")`.
    b_ok: bool,
    scrim: bool,
    dismiss: bool,
    /// Modal A bị `.disabled(true)`.
    disabled: bool,
    /// Nút `modal` A bị `.focusable(true)` (không có tác dụng: modal không bao giờ nhận focus).
    modal_focusable: bool,
    placement: Placement,
    width: Option<Length>,
    /// Nội dung của modal A cao `Fill`.
    fill_height: bool,
    msgs: Vec<Msg>,
    /// Phím được nhấn mà app nhìn thấy ở `on_platform_event` (chuyển tiếp từ widget "app đóng vai").
    forwarded: Vec<Key>,
    focus_results: Vec<bool>,
}

impl Demo {
    fn new() -> Self {
        Self {
            dark: false,
            open: false,
            open_b: false,
            show_canvas: true,
            broken: false,
            dialog_as_panel: false,
            content: Content::Confirm,
            initial: None,
            base_ok: false,
            b_ok: false,
            scrim: true,
            dismiss: true,
            disabled: false,
            modal_focusable: false,
            placement: Placement::Center,
            width: Some(Length::Fixed(240.0)),
            fill_height: false,
            msgs: Vec::new(),
            forwarded: Vec::new(),
            focus_results: Vec::new(),
        }
    }

    fn base(&self) -> El {
        let mut kids = vec![Element::button("Mở", Msg::Open).with_key("open")];
        if self.base_ok {
            kids.push(Element::button("Nền", Msg::Press("base_ok")).with_key("ok"));
        }
        if self.show_canvas {
            kids.push(
                Element::panel(vec![])
                    .surface(SurfaceRole::SurfaceVariant)
                    .focusable(true)
                    .key_capture(KeyCapture::ALL)
                    .height(Length::Fixed(100.0))
                    .width(Length::Fill(1.0))
                    .with_key("canvas"),
            );
        }
        kids.push(Element::button("Dưới", Msg::Press("under")).with_key("under"));
        Element::column(kids)
            .fill()
            .padding(Insets::all(8.0))
            .with_key("main")
    }

    fn content(&self) -> El {
        let inner = match self.content {
            Content::Confirm => Element::column(vec![
                Element::label("Xoá tệp này?").with_key("title"),
                Element::row(vec![
                    Element::button("Huỷ", Msg::Press("cancel")).with_key("cancel"),
                    Element::button("Xoá", Msg::Press("ok"))
                        .tone(Tone::Danger)
                        .with_key("ok"),
                ])
                .gap(8.0)
                .with_key("actions"),
            ]),
            Content::Palette => Element::column(vec![
                Element::label("> mở tệp")
                    .surface(SurfaceRole::SurfaceVariant)
                    .padding(Insets::symmetric(8.0, 4.0))
                    .width(Length::Fill(1.0)),
                Element::label("Mở tệp gần đây")
                    .surface(SurfaceRole::Selection)
                    .padding(Insets::symmetric(8.0, 4.0))
                    .width(Length::Fill(1.0)),
                Element::label("Mở thư mục")
                    .padding(Insets::symmetric(8.0, 4.0))
                    .width(Length::Fill(1.0)),
                Element::label("Mở cài đặt")
                    .padding(Insets::symmetric(8.0, 4.0))
                    .width(Length::Fill(1.0)),
            ]),
            Content::Terminal => Element::column(vec![
                Element::panel(vec![])
                    .focusable(true)
                    .key_capture(KeyCapture::ALL)
                    .height(Length::Fixed(40.0))
                    .with_key("term"),
                Element::button("Xoá", Msg::Press("ok")).with_key("ok"),
            ]),
            Content::NestedOk => Element::column(vec![
                Element::row(vec![
                    Element::button("Sâu", Msg::Press("deep_ok")).with_key("ok"),
                ])
                .with_key("left"),
                Element::button("Nông", Msg::Press("ok")).with_key("ok"),
            ]),
            Content::TwoBranchesOk => Element::column(vec![
                Element::row(vec![
                    Element::button("Huỷ", Msg::Press("cancel")).with_key("cancel"),
                    Element::button("Trái", Msg::Press("left_ok")).with_key("ok"),
                ])
                .with_key("left"),
                Element::row(vec![
                    Element::button("Phải", Msg::Press("right_ok")).with_key("ok"),
                ])
                .with_key("right"),
            ]),
        };
        inner.padding(Insets::all(16.0)).gap(8.0).with_key("body")
    }

    fn modal_a(&self) -> El {
        let content = if self.fill_height {
            self.content().height(Length::Fill(1.0))
        } else {
            self.content()
        };
        let mut m = Modal::new(content)
            .placement(self.placement)
            .scrim(self.scrim);
        if let Some(w) = self.width {
            m = m.width(w);
        }
        if self.dismiss {
            m = m.on_dismiss(Msg::Close);
        }
        if let Some(key) = self.initial {
            m = m.initial_focus(key);
        }
        let modal = Element::modal(m).disabled(self.disabled);
        let modal = if self.modal_focusable {
            modal.focusable(true)
        } else {
            modal
        };
        modal.with_key("dialog")
    }

    fn modal_b(&self) -> El {
        let mut kids = vec![
            Element::button("Một", Msg::Press("first_b")).with_key("first_b"),
            Element::button("Hai", Msg::Press("second_b")).with_key("second_b"),
        ];
        if self.b_ok {
            kids.push(Element::button("Ok", Msg::Press("b_ok")).with_key("ok"));
        }
        let content = Element::column(kids)
            .padding(Insets::all(16.0))
            .gap(8.0)
            .with_key("body");
        let mut m = Modal::new(content)
            .width(Length::Fixed(160.0))
            .on_dismiss(Msg::CloseB);
        if self.b_ok {
            m = m.initial_focus("ok");
        }
        Element::modal(m).with_key("dialog_b")
    }
}

impl Ui for Demo {
    type Msg = Msg;

    fn update(&mut self, _: Msg) {}

    fn view(&self) -> El {
        let mut layers = vec![self.base()];
        if self.open {
            layers.push(if self.dialog_as_panel {
                Element::panel(vec![]).with_key("dialog")
            } else {
                self.modal_a()
            });
        }
        if self.open_b {
            layers.push(self.modal_b());
        }
        if self.broken {
            layers.push(Element::label("a").with_key("dup"));
            layers.push(Element::label("b").with_key("dup"));
        }
        Element::stack(layers)
    }

    fn theme(&self) -> Theme {
        if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        }
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match &msg {
            Msg::Open => self.open = true,
            Msg::OpenFocusOk => {
                self.open = true;
                self.focus_results.push(cx.focus(&action("ok")));
            }
            Msg::Noop => {}
            Msg::OpenB => self.open_b = true,
            Msg::Close => self.open = false,
            Msg::CloseB => self.open_b = false,
            Msg::CloseAndDropCanvas => {
                self.open = false;
                self.show_canvas = false;
            }
            Msg::FocusUnder => self.focus_results.push(cx.focus(&under())),
            Msg::Press(_) => {}
        }
        self.msgs.push(msg);
    }

    fn on_platform_event(
        &mut self,
        event: &PlatformEvent,
        _cx: &mut UiCx<'_>,
    ) -> macon_ui::runtime::EventFlow {
        if let PlatformEvent::Key {
            key,
            state: ButtonState::Pressed,
            ..
        } = event
        {
            self.forwarded.push(key.clone());
        }
        macon_ui::runtime::EventFlow::Continue
    }
}

// ---------------------------------------------------------------------------------------------
// Hạ tầng
// ---------------------------------------------------------------------------------------------

fn under() -> WidgetId {
    WidgetId::from_keys(["main", "under"])
}

fn canvas() -> WidgetId {
    WidgetId::from_keys(["main", "canvas"])
}

fn dialog() -> WidgetId {
    WidgetId::from_keys(["dialog"])
}

fn body() -> WidgetId {
    WidgetId::from_keys(["dialog", "body"])
}

/// Widget `name` trong hộp xác nhận (`cancel`, `ok`).
fn action(name: &str) -> WidgetId {
    WidgetId::from_keys(["dialog", "body", "actions", name])
}

fn in_b(name: &str) -> WidgetId {
    WidgetId::from_keys(["dialog_b", "body", name])
}

fn harness(demo: Demo) -> Harness<Demo> {
    Harness::new(demo, VIEWPORT)
}

fn opened() -> Harness<Demo> {
    let mut demo = Demo::new();
    demo.open = true;
    harness(demo)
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

fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(Point::new(x, y), Size::new(w, h))
}

fn pointer(h: &mut Harness<Demo>, state: ButtonState, p: Point) {
    h.send(PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position: p,
    });
}

fn escape(h: &mut Harness<Demo>) {
    h.key(NamedKey::Escape);
}

fn golden_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/modal")
        .join(format!("{name}.txt"))
}

/// Tương phản chữ, cỡ chữ và vùng bấm đạt chuẩn (0 lỗi).
fn assert_clean(h: &Harness<Demo>, what: &str) {
    let theme = h.app().theme();
    let list = h.presented().expect("đã vẽ");
    let issues = audit_text_contrast(list, theme.colors.background);
    assert!(issues.is_empty(), "{what}: lỗi tương phản: {issues:#?}");
    let small = audit_text_sizes(list, 12.0);
    assert!(small.is_empty(), "{what}: chữ nhỏ hơn 12 dp: {small:#?}");
    let targets = audit_targets(h.ui_app(), &h.interactive_ids(), 24.0);
    assert!(targets.is_empty(), "{what}: vùng bấm nhỏ: {targets:#?}");
}

// ---------------------------------------------------------------------------------------------
// Layout
// ---------------------------------------------------------------------------------------------

#[test]
fn modal_fills_the_stack_and_centres_its_content() {
    let h = opened();
    assert_eq!(h.rect_of(&dialog()), Some(rect(0.0, 0.0, 400.0, 300.0)));
    let content = h.rect_of(&body()).expect("nội dung");
    assert_eq!(content.size.width, 240.0, "Modal::width(Fixed(240))");
    assert!(
        (content.origin.x - 80.0).abs() <= 0.5,
        "căn giữa ngang: {content:?}"
    );
    let centre_y = content.origin.y + content.size.height / 2.0;
    assert!((centre_y - 150.0).abs() <= 1.0, "căn giữa dọc: {content:?}");
}

#[test]
fn top_center_places_content_at_the_offset_below_the_top_edge() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.placement = Placement::TopCenter { offset: 40.0 };
    let h = harness(demo);
    let content = h.rect_of(&body()).expect("nội dung");
    assert_eq!(content.origin.y, 40.0);
    assert!((content.origin.x - 80.0).abs() <= 0.5, "{content:?}");
    assert_eq!(
        h.rect_of(&dialog()),
        Some(rect(0.0, 0.0, 400.0, 300.0)),
        "vùng phủ vẫn đầy cửa sổ"
    );
}

#[test]
fn width_fill_spans_the_overlay_and_default_hugs_the_content() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.width = Some(Length::Fill(1.0));
    assert_eq!(
        harness(demo).rect_of(&body()).map(|r| r.size.width),
        Some(400.0)
    );

    let mut demo = Demo::new();
    demo.open = true;
    demo.width = None;
    let hug = harness(demo).rect_of(&body()).expect("nội dung");
    assert!(hug.size.width > 0.0 && hug.size.width < 240.0, "{hug:?}");
}

#[test]
fn the_modal_node_is_in_the_resolved_tree_after_its_siblings() {
    let h = opened();
    let mut demo = Demo::new();
    demo.open = true;
    let ids: Vec<_> = resolve_ids(&demo.view())
        .expect("ids")
        .into_iter()
        .map(|w| (w.id, w.tag))
        .collect();
    let at = |id: &WidgetId| ids.iter().position(|(i, _)| i == id).expect("có");
    assert_eq!(ids[at(&dialog())].1, "modal");
    assert!(
        at(&dialog()) > at(&under()),
        "modal vẽ sau (nằm trên) phần còn lại"
    );
    assert_eq!(h.focused(), Some(action("cancel")));
}

// ---------------------------------------------------------------------------------------------
// Vẽ
// ---------------------------------------------------------------------------------------------

#[test]
fn scrim_covers_the_overlay_and_the_frame_is_a_large_radius_surface() {
    let h = opened();
    let theme = Theme::light();
    let all = rects(h.presented().expect("đã vẽ"));
    let scrim = all
        .iter()
        .position(|r| r.rect == rect(0.0, 0.0, 400.0, 300.0) && r.fill == theme.colors.scrim)
        .expect("có scrim phủ cửa sổ");
    let content = h.rect_of(&body()).expect("nội dung");
    let frame = all
        .iter()
        .position(|r| r.rect == content && r.fill == theme.colors.surface)
        .expect("có khung nội dung");
    assert!(frame > scrim, "khung vẽ sau (trên) scrim");
    assert_eq!(all[frame].corner_radius, theme.radius.large);
    let under_rect = h.rect_of(&under()).expect("nút dưới");
    let under_fill = all
        .iter()
        .position(|r| r.rect == under_rect)
        .expect("nút dưới được vẽ");
    assert!(under_fill < scrim, "lớp dưới vẽ trước scrim");
}

#[test]
fn scrim_false_draws_no_scrim_but_still_blocks_the_layer_below() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.scrim = false;
    let mut h = harness(demo);
    let theme = Theme::light();
    let all = rects(h.presented().expect("đã vẽ"));
    assert!(
        all.iter().all(|r| r.fill != theme.colors.scrim),
        "không có nền mờ"
    );
    h.click(&under());
    assert!(
        !h.app().msgs.contains(&Msg::Press("under")),
        "vẫn chặn lớp dưới"
    );
    assert_eq!(h.app().msgs, [Msg::Close], "nhấp lên vùng phủ vẫn đóng");
}

// ---------------------------------------------------------------------------------------------
// Mở: focus vào modal
// ---------------------------------------------------------------------------------------------

#[test]
fn opening_focuses_the_first_focusable_widget_in_the_modal() {
    let mut h = harness(Demo::new());
    assert_eq!(h.focused(), None);
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(action("cancel")));
}

#[test]
fn initial_focus_picks_the_widget_with_that_key() {
    let mut demo = Demo::new();
    demo.initial = Some("ok");
    let mut h = harness(demo);
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(action("ok")));
}

#[test]
fn initial_focus_only_looks_inside_its_own_modal() {
    // Nút `ok` của nền đứng trước modal trong cây, và modal B cũng có nút `ok`: mỗi modal nhận nút `ok` của chính nó.
    let mut demo = Demo::new();
    demo.initial = Some("ok");
    demo.base_ok = true;
    demo.b_ok = true;
    let mut h = harness(demo);
    h.post([Msg::Open]);
    assert_eq!(
        h.focused(),
        Some(action("ok")),
        "không lấy `main/ok` của nền"
    );
    h.post([Msg::OpenB]);
    assert_eq!(
        h.focused(),
        Some(in_b("ok")),
        "modal B lấy `ok` của chính nó, không lấy của modal A"
    );
}

#[test]
fn initial_focus_does_not_pick_a_same_key_widget_that_is_only_in_the_base() {
    // Modal không có widget focus được nào, nền có `main/ok` đứng trước: không ai nhận focus (không lấy `main/ok`).
    let mut demo = Demo::new();
    demo.initial = Some("ok");
    demo.base_ok = true;
    demo.content = Content::Palette;
    let mut h = harness(demo);
    h.post([Msg::Open]);
    assert_eq!(h.focused(), None);
}

#[test]
fn several_matches_in_one_modal_pick_the_shallowest() {
    // `left/ok` đứng trước trong cây nhưng sâu hơn `body/ok`: chọn `body/ok`.
    let mut demo = Demo::new();
    demo.initial = Some("ok");
    demo.content = Content::NestedOk;
    let mut h = harness(demo);
    h.post([Msg::Open]);
    assert_eq!(
        h.focused(),
        Some(WidgetId::from_keys(["dialog", "body", "ok"]))
    );
}

#[test]
fn several_matches_at_the_same_depth_pick_the_earliest_in_tree_order() {
    // `left/ok` (sau `left/cancel`) và `right/ok` cùng độ sâu: chọn `left/ok`, không phải widget đầu tiên (`left/cancel`).
    let mut demo = Demo::new();
    demo.initial = Some("ok");
    demo.content = Content::TwoBranchesOk;
    let mut h = harness(demo);
    h.post([Msg::Open]);
    assert_eq!(
        h.focused(),
        Some(WidgetId::from_keys(["dialog", "body", "left", "ok"]))
    );
}

#[test]
fn a_focusable_modal_element_never_takes_the_initial_focus_from_its_content() {
    // `.focusable(true)` trên nút `modal` không biến nó thành đích: focus vào nút đầu tiên của nội dung.
    let mut demo = Demo::new();
    demo.modal_focusable = true;
    let mut h = harness(demo);
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(action("cancel")));
    assert!(
        !h.interactive_ids().is_empty(),
        "nội dung vẫn tương tác được"
    );
}

#[test]
fn a_focusable_modal_element_loses_to_initial_focus_and_stays_out_of_the_tab_order() {
    // Khóa `initial_focus` trùng khóa của chính modal (`dialog`) cũng không chọn modal; `ok` thắng khi có.
    let mut demo = Demo::new();
    demo.modal_focusable = true;
    demo.initial = Some("dialog");
    let mut h = harness(demo);
    h.post([Msg::Open]);
    assert_eq!(
        h.focused(),
        Some(action("cancel")),
        "khóa của modal không khớp"
    );

    let mut demo = Demo::new();
    demo.modal_focusable = true;
    demo.initial = Some("ok");
    let mut h = harness(demo);
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(action("ok")));
    h.press("Tab");
    assert_eq!(h.focused(), Some(action("cancel")));
    h.press("Tab");
    assert_eq!(h.focused(), Some(action("ok")), "Tab không dừng ở modal");
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(action("cancel")));
    h.press("Shift+Tab");
    assert_eq!(
        h.focused(),
        Some(action("ok")),
        "Shift+Tab cũng không dừng ở modal"
    );
}

#[test]
fn a_focusable_modal_element_without_focusable_content_leaves_nobody_focused() {
    // Quy tắc: modal không tự nhận focus kể cả khi nội dung không có widget focus được: không ai giữ focus.
    let mut demo = Demo::new();
    demo.modal_focusable = true;
    demo.content = Content::Palette;
    let mut h = harness(demo);
    h.click(&canvas());
    assert_eq!(h.focused(), Some(canvas()));
    h.post([Msg::Open]);
    assert_eq!(h.focused(), None);
    h.press("Tab");
    assert_eq!(h.focused(), None, "Tab không có đích");
}

#[test]
fn an_unknown_initial_focus_key_falls_back_to_the_first_focusable() {
    let mut demo = Demo::new();
    demo.initial = Some("không-có");
    let mut h = harness(demo);
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(action("cancel")));
}

#[test]
fn a_modal_without_focusable_widgets_takes_focus_away_from_the_layer_below() {
    let mut demo = Demo::new();
    demo.content = Content::Palette;
    let mut h = harness(demo);
    h.click(&canvas());
    assert_eq!(h.focused(), Some(canvas()));
    h.post([Msg::Open]);
    assert_eq!(h.focused(), None, "canvas nằm dưới modal nên mất focus");
}

#[test]
fn a_modal_present_in_the_first_frame_gets_focus() {
    assert_eq!(opened().focused(), Some(action("cancel")));
}

// ---------------------------------------------------------------------------------------------
// Phạm vi focus
// ---------------------------------------------------------------------------------------------

#[test]
fn tab_and_shift_tab_cycle_inside_the_modal_only() {
    let mut h = opened();
    assert_eq!(h.focused(), Some(action("cancel")));
    h.press("Tab");
    assert_eq!(h.focused(), Some(action("ok")));
    h.press("Tab");
    assert_eq!(
        h.focused(),
        Some(action("cancel")),
        "quay vòng, không ra nút Mở/canvas bên dưới"
    );
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(action("ok")));
}

#[test]
fn the_focus_escape_chord_stays_inside_the_modal() {
    let mut h = opened();
    h.press("Ctrl+Shift+F6");
    assert_eq!(h.focused(), Some(action("ok")));
}

#[test]
fn ui_cx_focus_refuses_widgets_under_the_modal() {
    let mut h = opened();
    h.post([Msg::FocusUnder]);
    assert_eq!(h.app().focus_results, [false]);
    assert_eq!(h.focused(), Some(action("cancel")));
}

#[test]
fn only_widgets_of_the_modal_are_interactive() {
    let h = opened();
    assert_eq!(h.interactive_ids(), [action("cancel"), action("ok")]);
    let closed = harness(Demo::new());
    assert!(closed.interactive_ids().contains(&under()));
}

// ---------------------------------------------------------------------------------------------
// Chặn lớp dưới
// ---------------------------------------------------------------------------------------------

#[test]
fn widgets_below_get_no_hover_and_no_click() {
    let mut h = harness(Demo::new());
    let under_rect = h.rect_of(&under()).expect("nút dưới");
    let spot = Point::new(
        under_rect.origin.x + under_rect.size.width / 2.0,
        under_rect.origin.y + under_rect.size.height / 2.0,
    );
    h.hover(spot);
    assert_eq!(h.ui_app().runtime().hovered(), Some(&under()));
    h.post([Msg::Open]);
    assert_ne!(
        h.ui_app().runtime().hovered(),
        Some(&under()),
        "modal mở thì hover của lớp dưới bị bỏ"
    );
    h.click_at(spot);
    assert!(
        !h.app().msgs.contains(&Msg::Press("under")),
        "nút bên dưới không nhận nhấp: {:?}",
        h.app().msgs
    );
}

#[test]
fn a_modal_opening_while_a_lower_button_is_pressed_cancels_that_click() {
    let mut h = harness(Demo::new());
    let r = h.rect_of(&under()).expect("nút dưới");
    let spot = Point::new(r.origin.x + 4.0, r.origin.y + 4.0);
    h.hover(spot);
    pointer(&mut h, ButtonState::Pressed, spot);
    h.post([Msg::Open]);
    assert!(
        !h.ui_app().runtime().state(&under()).expect("có").pressed,
        "nút dưới hết bị nhấn khi modal mở"
    );
    // Modal đóng trước khi nhả: nhả lên nút cũ cũng không phát nhấp (capture đã bị huỷ lúc modal mở).
    h.post([Msg::Close]);
    pointer(&mut h, ButtonState::Released, spot);
    assert_eq!(
        h.app().msgs,
        [Msg::Open, Msg::Close],
        "không có Press(under)"
    );
}

// ---------------------------------------------------------------------------------------------
// Đóng: nhấp scrim, Esc, trả focus
// ---------------------------------------------------------------------------------------------

#[test]
fn clicking_the_scrim_dismisses() {
    let mut h = opened();
    h.click_at(Point::new(390.0, 10.0));
    assert_eq!(h.app().msgs, [Msg::Close]);
}

#[test]
fn clicking_empty_space_inside_the_content_does_not_dismiss() {
    let mut h = opened();
    h.click(&WidgetId::from_keys(["dialog", "body", "title"]));
    assert!(h.app().msgs.is_empty(), "{:?}", h.app().msgs);
}

#[test]
fn clicking_a_button_in_the_modal_activates_it_and_does_not_dismiss() {
    let mut h = opened();
    h.click(&action("ok"));
    assert_eq!(h.app().msgs, [Msg::Press("ok")]);
    assert_eq!(h.focused(), Some(action("ok")));
}

#[test]
fn escape_dismisses_the_top_modal() {
    let mut h = opened();
    escape(&mut h);
    assert_eq!(h.app().msgs, [Msg::Close]);
    assert!(h.app().forwarded.is_empty(), "Esc không lọt ra app");
}

#[test]
fn escape_is_swallowed_when_the_modal_has_no_on_dismiss() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.dismiss = false;
    let mut h = harness(demo);
    escape(&mut h);
    assert!(h.app().msgs.is_empty());
    assert!(h.app().forwarded.is_empty());
    h.click_at(Point::new(390.0, 10.0));
    assert!(
        h.app().msgs.is_empty(),
        "nhấp scrim cũng không có gì để phát"
    );
}

#[test]
fn a_focused_widget_that_holds_escape_gets_it_instead_of_the_modal() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.content = Content::Terminal;
    let mut h = harness(demo);
    let term = WidgetId::from_keys(["dialog", "body", "term"]);
    assert_eq!(h.focused(), Some(term));
    escape(&mut h);
    assert!(
        h.app().msgs.is_empty(),
        "modal không đóng: {:?}",
        h.app().msgs
    );
    assert_eq!(h.app().forwarded, [Key::Named(NamedKey::Escape)]);
    // Thoát focus lock thì Esc lại đóng modal.
    h.press("Ctrl+Shift+F6");
    assert_eq!(
        h.focused(),
        Some(WidgetId::from_keys(["dialog", "body", "ok"]))
    );
    escape(&mut h);
    assert_eq!(h.app().msgs, [Msg::Close]);
}

#[test]
fn closing_returns_focus_to_the_canvas_that_had_it() {
    let mut h = harness(Demo::new());
    h.click(&canvas());
    assert_eq!(h.focused(), Some(canvas()));
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(action("cancel")));
    escape(&mut h);
    assert_eq!(h.focused(), Some(canvas()), "focus trả về canvas");
    // Mở lần nữa rồi đóng bằng nhấp scrim: cũng trả về.
    h.post([Msg::Open]);
    assert_eq!(h.focused(), Some(action("cancel")));
    h.click_at(Point::new(390.0, 290.0));
    assert_eq!(h.focused(), Some(canvas()));
}

#[test]
fn closing_without_a_previous_focus_leaves_no_focus() {
    let mut h = harness(Demo::new());
    h.post([Msg::Open]);
    escape(&mut h);
    assert_eq!(h.focused(), None);
}

#[test]
fn focus_is_not_restored_to_a_widget_that_left_the_tree() {
    let mut h = harness(Demo::new());
    h.click(&canvas());
    h.post([Msg::Open]);
    h.post([Msg::CloseAndDropCanvas]);
    assert_eq!(h.focused(), None, "canvas đã biến mất cùng lúc modal đóng");
    assert!(!h.ui_app().runtime().contains(&canvas()));
}

#[test]
fn closing_returns_focus_to_the_button_that_opened_the_modal() {
    // Nút Mở nhận focus khi người dùng nhấp; mở modal rồi đóng thì focus trả về chính nút Mở.
    let mut h = harness(Demo::new());
    h.click(&WidgetId::from_keys(["main", "open"]));
    assert_eq!(h.app().msgs, [Msg::Open]);
    assert_eq!(h.focused(), Some(action("cancel")));
    escape(&mut h);
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["main", "open"])));
}

// ---------------------------------------------------------------------------------------------
// Hai modal chồng nhau
// ---------------------------------------------------------------------------------------------

#[test]
fn with_two_stacked_modals_focus_lives_in_the_top_one() {
    let mut h = harness(Demo::new());
    h.click(&canvas());
    h.post([Msg::Open]);
    h.post([Msg::OpenB]);
    assert_eq!(h.focused(), Some(in_b("first_b")), "focus ở modal trên");
    h.press("Tab");
    assert_eq!(h.focused(), Some(in_b("second_b")));
    h.press("Tab");
    assert_eq!(
        h.focused(),
        Some(in_b("first_b")),
        "Tab không ra modal dưới"
    );
    assert_eq!(
        h.interactive_ids(),
        [in_b("first_b"), in_b("second_b")],
        "widget của modal dưới không tương tác được"
    );
}

#[test]
fn escape_closes_only_the_top_modal_and_focus_walks_back_down() {
    let mut h = harness(Demo::new());
    h.click(&canvas());
    h.post([Msg::Open]);
    h.post([Msg::OpenB]);
    escape(&mut h);
    assert_eq!(h.app().msgs.last(), Some(&Msg::CloseB));
    assert_eq!(h.focused(), Some(action("cancel")), "về modal dưới");
    escape(&mut h);
    assert_eq!(h.app().msgs.last(), Some(&Msg::Close));
    assert_eq!(h.focused(), Some(canvas()), "về canvas");
}

#[test]
fn closing_the_lower_modal_first_keeps_focus_in_the_top_one_and_restores_at_the_end() {
    // Modal dưới đóng khi modal trên còn mở: focus ở modal trên không đổi; khi modal trên đóng, focus về canvas.
    let mut h = harness(Demo::new());
    h.click(&canvas());
    h.post([Msg::Open]);
    h.post([Msg::OpenB]);
    h.post([Msg::Close]);
    assert_eq!(h.focused(), Some(in_b("first_b")));
    escape(&mut h);
    assert_eq!(h.focused(), Some(canvas()));
}

// ---------------------------------------------------------------------------------------------
// Các đường biên của vòng đời modal
// ---------------------------------------------------------------------------------------------

#[test]
fn ui_cx_focus_requested_in_the_message_that_opens_the_modal_wins_over_the_initial_focus() {
    let mut h = harness(Demo::new());
    h.post([Msg::OpenFocusOk]);
    assert_eq!(
        h.app().focus_results,
        [false],
        "ok chưa có trong cây lúc xin"
    );
    assert_eq!(
        h.focused(),
        Some(action("ok")),
        "áp ở khung kế, sau focus ban đầu"
    );
}

#[test]
fn a_failed_rebuild_keeps_the_modal_and_the_saved_focus() {
    let mut h = harness(Demo::new());
    h.click(&canvas());
    h.post([Msg::Open]);
    h.app_mut().broken = true;
    h.post([Msg::Noop]);
    assert!(h.ui_app().last_error().is_some(), "dựng khung lỗi");
    assert_eq!(h.focused(), Some(action("cancel")));
    h.app_mut().broken = false;
    h.post([Msg::Noop]);
    assert!(h.ui_app().last_error().is_none());
    escape(&mut h);
    assert_eq!(
        h.focused(),
        Some(canvas()),
        "ngăn xếp khôi phục sống qua khung lỗi"
    );
}

#[test]
fn a_modal_replaced_by_another_kind_counts_as_closed() {
    let mut h = harness(Demo::new());
    h.click(&canvas());
    h.post([Msg::Open]);
    h.app_mut().dialog_as_panel = true;
    h.post([Msg::Noop]);
    assert_eq!(
        h.focused(),
        Some(canvas()),
        "không còn modal: focus về canvas"
    );
    assert_eq!(
        h.interactive_ids().first(),
        Some(&WidgetId::from_keys(["main", "open"])),
        "lớp dưới tương tác lại được"
    );
    // Modal quay lại tại cùng id: mở như mới.
    h.app_mut().dialog_as_panel = false;
    h.post([Msg::Noop]);
    assert_eq!(h.focused(), Some(action("cancel")));
}

#[test]
fn a_modal_element_without_content_does_not_panic_and_still_dismisses() {
    struct Bare(Vec<Msg>);
    impl Ui for Bare {
        type Msg = Msg;
        fn update(&mut self, msg: Msg) {
            self.0.push(msg);
        }
        fn view(&self) -> El {
            // Dựng tay (không qua `Element::modal`): phải tự đặt `fill` để có vùng.
            Element::stack(vec![
                Element::new(macon_ui::components::ElementKind::Modal {
                    on_dismiss: Some(Msg::Close),
                    placement: Placement::Center,
                    scrim: true,
                    initial_focus: None,
                })
                .fill(),
            ])
        }
    }
    let mut h = Harness::new(Bare(Vec::new()), VIEWPORT);
    assert_eq!(h.focused(), None);
    h.key(NamedKey::Escape);
    h.click_at(Point::new(5.0, 5.0));
    assert_eq!(h.app().0, [Msg::Close, Msg::Close], "Esc rồi nhấp scrim");
}

#[test]
fn a_hostile_top_center_offset_still_lays_out_to_finite_rects() {
    for offset in [-50.0, f32::NAN, f32::INFINITY, 1.0e9] {
        let mut demo = Demo::new();
        demo.open = true;
        demo.placement = Placement::TopCenter { offset };
        let h = harness(demo);
        let content = h.rect_of(&body()).expect("nội dung");
        for v in [
            content.origin.x,
            content.origin.y,
            content.size.width,
            content.size.height,
        ] {
            assert!(v.is_finite(), "offset {offset}: {content:?}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Review overlay-r1: bảng hành động × trạng thái (`changes/U-OVERLAY.md`)
// ---------------------------------------------------------------------------------------------

/// Điểm giữa của `r`.
fn centre(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

/// `c` mờ theo alpha vô hiệu của `theme` (như `Painter::fade`).
fn faded(c: Color, theme: &Theme) -> Color {
    Color::new(
        c.r,
        c.g,
        c.b,
        (c.a * theme.colors.state_layers.disabled).clamp(0.0, 1.0),
    )
}

/// Cây luôn là `[nền, A, B]`: B là modal trên cùng dù mở trước A. Mở A (nằm dưới) không được lấy focus của B; Esc đóng
/// B (trên cùng theo cây), focus vào A; Esc nữa đóng A, focus về canvas đã lưu khi B mở.
#[test]
fn opening_a_lower_modal_after_the_top_one_keeps_focus_in_the_top_one() {
    let mut h = harness(Demo::new());
    h.click(&canvas());
    h.post([Msg::OpenB]);
    h.press("Tab");
    assert_eq!(h.focused(), Some(in_b("second_b")));
    h.post([Msg::Open]);
    assert_eq!(
        h.focused(),
        Some(in_b("second_b")),
        "mở A bên dưới không lấy focus của B"
    );
    assert_eq!(h.interactive_ids(), [in_b("first_b"), in_b("second_b")]);
    escape(&mut h);
    assert_eq!(
        h.app().msgs.last(),
        Some(&Msg::CloseB),
        "Esc theo modal trên cùng của cây"
    );
    assert_eq!(
        h.focused(),
        Some(action("cancel")),
        "đóng B: focus vào A, nay trên cùng"
    );
    escape(&mut h);
    assert_eq!(h.app().msgs.last(), Some(&Msg::Close));
    assert_eq!(h.focused(), Some(canvas()), "đóng A: về canvas");
}

/// Mở B rồi A, đóng A (dưới) trước: focus ở B không đổi; đóng B thì về canvas.
#[test]
fn opening_b_then_a_and_closing_a_first_keeps_focus_in_b_then_restores_the_canvas() {
    let mut h = harness(Demo::new());
    h.click(&canvas());
    h.post([Msg::OpenB]);
    h.post([Msg::Open]);
    h.post([Msg::Close]);
    assert_eq!(h.focused(), Some(in_b("first_b")));
    escape(&mut h);
    assert_eq!(h.app().msgs.last(), Some(&Msg::CloseB));
    assert_eq!(h.focused(), Some(canvas()));
}

/// Hai modal xuất hiện trong cùng một khung: chỉ modal trên cùng nhận focus; đóng lần lượt thì focus đi xuống.
#[test]
fn two_modals_opening_in_the_same_frame_focus_only_the_top_one() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.open_b = true;
    let mut h = harness(demo);
    assert_eq!(h.focused(), Some(in_b("first_b")));
    escape(&mut h);
    assert_eq!(h.focused(), Some(action("cancel")));
    escape(&mut h);
    assert_eq!(h.focused(), None, "trước đó không ai giữ focus");
}

/// Hàng "nút trong modal dưới" của bảng, theo cả hai thứ tự mở: nhấp lên nút của A thuộc về scrim của B, Enter đi
/// tới widget đang focus của B, Tab không vào A.
#[test]
fn a_lower_modal_is_covered_by_the_top_one_in_either_opening_order() {
    for order in [[Msg::Open, Msg::OpenB], [Msg::OpenB, Msg::Open]] {
        let what = format!("{order:?}");
        let mut h = harness(Demo::new());
        for msg in order {
            h.post([msg]); // mỗi modal mở ở một khung riêng
        }
        assert_eq!(h.focused(), Some(in_b("first_b")), "{what}");
        h.key(NamedKey::Enter);
        assert_eq!(h.app().msgs.last(), Some(&Msg::Press("first_b")), "{what}");
        for _ in 0..3 {
            h.press("Tab");
            assert!(
                h.focused()
                    .is_some_and(|f| f.is_descendant_of(&WidgetId::from_keys(["dialog_b"]))),
                "{what}: Tab không ra khỏi B"
            );
        }
        let cancel = h.rect_of(&action("cancel")).expect("nút của A");
        let b_body = h
            .rect_of(&WidgetId::from_keys(["dialog_b", "body"]))
            .expect("nội dung B");
        let spot = Point::new(cancel.origin.x + 2.0, centre(cancel).y);
        assert!(!b_body.contains(spot), "{what}: điểm nằm trên scrim của B");
        h.click_at(spot);
        assert!(
            !h.app().msgs.contains(&Msg::Press("cancel")),
            "{what}: {:?}",
            h.app().msgs
        );
        assert_eq!(h.app().msgs.last(), Some(&Msg::CloseB), "{what}");
    }
}

/// `TopCenter` với offset lớn hơn chỗ trống: nội dung bám mép dưới, nằm trọn trong cửa sổ, vẫn bấm và focus được.
#[test]
fn a_top_center_offset_larger_than_the_room_keeps_the_content_inside() {
    for offset in [1.0e9, 1.0e30, f32::MAX] {
        let mut demo = Demo::new();
        demo.open = true;
        demo.placement = Placement::TopCenter { offset };
        let mut h = harness(demo);
        let content = h.rect_of(&body()).expect("nội dung");
        let bottom = content.origin.y + content.size.height;
        assert!(
            content.origin.y >= 0.0 && (bottom - VIEWPORT.height).abs() <= 0.5,
            "offset {offset}: {content:?}"
        );
        assert_eq!(
            h.interactive_ids(),
            [action("cancel"), action("ok")],
            "offset {offset}"
        );
        assert_eq!(h.focused(), Some(action("cancel")), "offset {offset}");
        h.click(&action("ok"));
        assert_eq!(h.app().msgs, [Msg::Press("ok")], "offset {offset}");
    }
}

/// Offset không hợp lệ (âm, NaN, vô hạn) coi là 0: nội dung ở mép trên, trong cửa sổ, tương tác được.
#[test]
fn an_invalid_top_center_offset_puts_the_content_at_the_top_edge() {
    for offset in [-50.0, -1.0e9, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let mut demo = Demo::new();
        demo.open = true;
        demo.placement = Placement::TopCenter { offset };
        let h = harness(demo);
        let content = h.rect_of(&body()).expect("nội dung");
        assert_eq!(content.origin.y, 0.0, "offset {offset}: {content:?}");
        assert_eq!(
            h.interactive_ids(),
            [action("cancel"), action("ok")],
            "offset {offset}"
        );
    }
}

/// Nội dung cao hơn cửa sổ: bám mép trên, widget nằm hoàn toàn ngoài cửa sổ không focus được, không bấm được.
#[test]
fn widgets_of_a_modal_outside_the_viewport_are_neither_focusable_nor_clickable() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.content = Content::Terminal;
    let mut h = Harness::new(demo, Size::new(400.0, 60.0));
    let term = WidgetId::from_keys(["dialog", "body", "term"]);
    let ok = WidgetId::from_keys(["dialog", "body", "ok"]);
    let ok_rect = h.rect_of(&ok).expect("nút ok trong layout");
    assert!(
        ok_rect.origin.y >= 60.0,
        "ok nằm dưới mép cửa sổ: {ok_rect:?}"
    );
    assert_eq!(h.rect_of(&body()).map(|r| r.origin.y), Some(0.0));
    assert_eq!(h.focused(), Some(term.clone()));
    assert_eq!(h.interactive_ids(), [term]);
    h.press("Ctrl+Shift+F6");
    assert_eq!(
        h.focused(),
        None,
        "thoát focus không rơi vào ok ngoài cửa sổ"
    );
    h.click_at(centre(ok_rect));
    assert!(
        !h.app().msgs.contains(&Msg::Press("ok")),
        "{:?}",
        h.app().msgs
    );
}

/// Review overlay-r3 (nhỏ): một quy tắc vùng nhìn cho MỌI widget. Không có modal, nút nằm hoàn toàn ngoài cửa sổ cũng
/// không có trong `interactive_ids`, không vào vòng Tab và không bấm được; nút bị mép cửa sổ cắt một phần vẫn đủ điều
/// kiện.
#[test]
fn widgets_outside_the_window_are_not_interactive_without_a_modal_either() {
    struct Tall(Vec<Msg>);
    impl Ui for Tall {
        type Msg = Msg;
        fn update(&mut self, msg: Msg) {
            self.0.push(msg);
        }
        fn view(&self) -> El {
            Element::column(
                ["a", "b", "c"]
                    .map(|k| {
                        Element::button(k, Msg::Press(k))
                            .with_key(k)
                            .height(Length::Fixed(40.0))
                    })
                    .to_vec(),
            )
            .gap(0.0)
        }
    }
    let mut h = Harness::new(Tall(Vec::new()), Size::new(200.0, 60.0));
    let [a, b, c] = ["a", "b", "c"].map(|k| WidgetId::from_keys([k]));
    let (b_rect, c_rect) = (h.rect_of(&b).unwrap(), h.rect_of(&c).unwrap());
    assert!(
        b_rect.origin.y < 60.0 && b_rect.origin.y + b_rect.size.height > 60.0,
        "b bị mép cắt một phần: {b_rect:?}"
    );
    assert!(c_rect.origin.y >= 60.0, "c nằm dưới mép cửa sổ: {c_rect:?}");
    assert_eq!(h.interactive_ids(), [a.clone(), b.clone()]);
    h.press("Tab");
    assert_eq!(h.focused(), Some(a.clone()));
    h.press("Tab");
    assert_eq!(h.focused(), Some(b.clone()));
    h.press("Tab");
    assert_eq!(h.focused(), Some(a), "quay vòng, bỏ qua c ngoài cửa sổ");
    // Con trỏ ngoài cửa sổ (đang kéo) cũng không trúng c.
    h.click_at(centre(c_rect));
    h.click(&b);
    assert_eq!(h.app().0, [Msg::Press("b")]);
}

/// Review overlay-r6 #2: một modal nằm hoàn toàn ngoài cửa sổ (không có vùng với tới được) VẪN là phạm vi input: nó chặn
/// nền (an toàn hơn để người dùng tương tác với nền khi có modal mở mà không thấy), focus rơi về không ai (mọi widget
/// trong nó có vùng rỗng), Tab không lọt ra nền, và Esc vẫn đóng modal rồi trả focus về nền.
#[test]
fn a_modal_clipped_out_of_the_window_still_blocks_the_base_and_esc_closes_it() {
    struct Off {
        open: bool,
        msgs: Vec<Msg>,
    }
    impl Ui for Off {
        type Msg = Msg;
        fn update(&mut self, msg: Msg) {
            match msg {
                Msg::Open => self.open = true,
                Msg::Close => self.open = false,
                _ => {}
            }
            self.msgs.push(msg);
        }
        fn view(&self) -> El {
            // Nền chiếm đúng cửa sổ (60 dp); ngăn xếp chứa modal nằm ngay dưới, ngoài cửa sổ.
            let mut layer = vec![];
            if self.open {
                let content =
                    Element::column(vec![Element::button("Ok", Msg::Press("ok")).with_key("ok")])
                        .with_key("body");
                layer.push(
                    Element::modal(Modal::new(content).on_dismiss(Msg::Close)).with_key("dialog"),
                );
            }
            Element::column(vec![
                Element::button("Nền", Msg::Press("bg"))
                    .with_key("bg")
                    .height(Length::Fixed(60.0)),
                Element::stack(layer)
                    .with_key("layer")
                    .height(Length::Fixed(50.0)),
            ])
            .gap(0.0)
        }
    }
    let mut h = Harness::new(
        Off {
            open: false,
            msgs: Vec::new(),
        },
        Size::new(200.0, 60.0),
    );
    let bg = WidgetId::from_keys(["bg"]);
    let bg_centre = centre(h.rect_of(&bg).expect("nút nền"));
    h.press("Tab");
    assert_eq!(h.focused(), Some(bg.clone()), "không modal: Tab vào nền");

    h.post([Msg::Open]);
    let dialog = WidgetId::from_keys(["layer", "dialog"]);
    let rect = h.rect_of(&dialog).expect("modal trong layout");
    assert!(rect.origin.y >= 60.0, "modal nằm ngoài cửa sổ: {rect:?}");
    assert_eq!(
        h.focused(),
        None,
        "nền mất focus, không widget nào trong modal với tới được"
    );
    assert!(h.interactive_ids().is_empty(), "{:?}", h.interactive_ids());
    h.press("Tab");
    assert_eq!(h.focused(), None, "Tab không lọt ra nền");
    h.click_at(bg_centre);
    assert!(
        !h.app().msgs.contains(&Msg::Press("bg")),
        "nền vẫn bị chặn: {:?}",
        h.app().msgs
    );

    h.key(NamedKey::Escape);
    assert_eq!(
        h.app().msgs.last(),
        Some(&Msg::Close),
        "Esc vẫn đóng modal vô hình"
    );
    assert!(!h.app().open);
    assert_eq!(h.focused(), Some(bg.clone()), "focus trả về nền");
    h.click_at(bg_centre);
    assert_eq!(
        h.app().msgs.last(),
        Some(&Msg::Press("bg")),
        "nền bấm được lại"
    );
}

/// Trục bị ép về 0 trên chính nút `modal` (review overlay-r7).
#[derive(Debug, Clone, Copy)]
enum Squash {
    Width,
    Height,
}

/// Review overlay-r7: modal có rect **rỗng** sau layout (`.width(Fixed(0))` hay `.height(Fixed(0))` trên phần tử trả về từ
/// `Element::modal`) mà nội dung `Fixed` lớn vẫn tràn vào cửa sổ (layout của modal không cắt con). Chính sách: modal như thế
/// không có vùng với tới được, nên MỌI hậu duệ của nó bị cắt theo vùng đó: không focus được, không trúng hit-test, không
/// có trong `interactive_ids`; modal vẫn chặn nền (overlay-r6) và Esc vẫn đóng nó. Đột biến "bỏ cắt hậu duệ" (`voids` ở
/// `InputIndex::build`) làm đỏ: nút `ok` nhận focus khi modal mở.
fn a_squashed_modal_cuts_its_overflowing_content(squash: Squash) {
    struct Squashed {
        squash: Squash,
        open: bool,
        msgs: Vec<Msg>,
    }
    impl Ui for Squashed {
        type Msg = Msg;
        fn update(&mut self, msg: Msg) {
            match msg {
                Msg::Open => self.open = true,
                Msg::Close => self.open = false,
                _ => {}
            }
            self.msgs.push(msg);
        }
        fn view(&self) -> El {
            let mut layers = vec![
                Element::column(vec![
                    Element::button("Nền", Msg::Press("bg")).with_key("bg"),
                ])
                .with_key("main"),
            ];
            if self.open {
                let content = Element::column(vec![
                    Element::button("Ok", Msg::Press("ok"))
                        .with_key("ok")
                        .width(Length::Fixed(160.0))
                        .height(Length::Fixed(40.0)),
                ])
                .with_key("body");
                let modal = Element::modal(Modal::new(content).on_dismiss(Msg::Close));
                let modal = match self.squash {
                    Squash::Width => modal.width(Length::Fixed(0.0)),
                    Squash::Height => modal.height(Length::Fixed(0.0)),
                };
                layers.push(modal.with_key("dialog"));
            }
            Element::stack(layers)
        }
    }
    let mut h = Harness::new(
        Squashed {
            squash,
            open: false,
            msgs: Vec::new(),
        },
        VIEWPORT,
    );
    let bg = WidgetId::from_keys(["main", "bg"]);
    let bg_centre = centre(h.rect_of(&bg).expect("nút nền"));
    h.press("Tab");
    assert_eq!(h.focused(), Some(bg.clone()), "không modal: Tab vào nền");

    h.post([Msg::Open]);
    let modal_rect = h.rect_of(&dialog()).expect("modal trong layout");
    let squashed = match squash {
        Squash::Width => modal_rect.size.width,
        Squash::Height => modal_rect.size.height,
    };
    assert_eq!(
        squashed, 0.0,
        "{squash:?}: modal có rect rỗng: {modal_rect:?}"
    );
    let ok = WidgetId::from_keys(["dialog", "body", "ok"]);
    let ok_rect = h.rect_of(&ok).expect("nút ok trong layout");
    let window = rect(0.0, 0.0, VIEWPORT.width, VIEWPORT.height);
    assert!(
        ok_rect.size.width > 0.0
            && ok_rect.size.height > 0.0
            && ok_rect.origin.x >= 0.0
            && ok_rect.origin.y >= 0.0
            && ok_rect.origin.x + ok_rect.size.width <= window.size.width
            && ok_rect.origin.y + ok_rect.size.height <= window.size.height,
        "{squash:?}: tiền đề: nút ok tràn ra ngoài modal, nằm trọn trong cửa sổ: {ok_rect:?}"
    );
    assert!(
        !inside(ok_rect, bg_centre),
        "{squash:?}: tiền đề: ok không che nút nền"
    );
    assert_eq!(
        h.focused(),
        None,
        "{squash:?}: nền mất focus, nút trong modal rỗng không nhận focus"
    );
    assert!(
        h.interactive_ids().is_empty(),
        "{squash:?}: {:?}",
        h.interactive_ids()
    );
    // Review overlay-r8: truyền **thẳng** id của `ok` (không qua `interactive_ids`) vào `audit_targets`: vùng đo là vùng
    // hit-test dùng (rỗng), không phải hộp layout 160 x 40 nằm trọn trong cửa sổ. Đột biến "audit đọc lại vùng từ layout"
    // làm đỏ chỗ này.
    let issues = audit_targets(h.ui_app(), std::slice::from_ref(&ok), 24.0);
    assert_eq!(
        issues.len(),
        1,
        "{squash:?}: ok không bấm được thì không đủ lớn: {issues:?}"
    );
    let size = issues[0].size;
    assert!(
        !(size.width > 0.0 && size.height > 0.0),
        "{squash:?}: vùng bấm của ok rỗng: {issues:?}"
    );
    h.press("Tab");
    assert_eq!(
        h.focused(),
        None,
        "{squash:?}: Tab không vào ok, không lọt ra nền"
    );
    h.click_at(centre(ok_rect));
    h.click_at(bg_centre);
    assert!(
        !h.app().msgs.contains(&Msg::Press("ok")) && !h.app().msgs.contains(&Msg::Press("bg")),
        "{squash:?}: ok không trúng hit-test, nền vẫn bị chặn: {:?}",
        h.app().msgs
    );

    h.key(NamedKey::Escape);
    assert_eq!(
        h.app().msgs.last(),
        Some(&Msg::Close),
        "{squash:?}: Esc vẫn đóng modal rỗng"
    );
    assert_eq!(h.focused(), Some(bg), "{squash:?}: focus trả về nền");
}

/// `p` nằm trong `r`.
fn inside(r: Rect, p: Point) -> bool {
    p.x >= r.origin.x
        && p.x < r.origin.x + r.size.width
        && p.y >= r.origin.y
        && p.y < r.origin.y + r.size.height
}

#[test]
fn a_zero_width_modal_cuts_its_overflowing_content() {
    a_squashed_modal_cuts_its_overflowing_content(Squash::Width);
}

#[test]
fn a_zero_height_modal_cuts_its_overflowing_content() {
    a_squashed_modal_cuts_its_overflowing_content(Squash::Height);
}

// ---------------------------------------------------------------------------------------------
// Review overlay-r2
// ---------------------------------------------------------------------------------------------

/// Hai cỡ (dp) bằng nhau trong sai số snap theo pixel (hai cạnh snap riêng).
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() <= 1.0
}

/// Nội dung cao `Fill` với `TopCenter`: offset bằng hoặc lớn hơn chiều cao vùng phủ không còn ép nội dung về 0 (từng
/// cho `h = 0` ở `y = 300`, ngoài cửa sổ, không focus được). Offset lấn một phần: giữ cỡ tự nhiên, bám mép dưới. Offset
/// nhỏ: đầy phần dưới offset. Offset không hợp lệ: coi là 0, đầy cả vùng phủ.
#[test]
fn a_fill_height_content_keeps_its_natural_height_under_any_top_center_offset() {
    let natural = {
        let mut demo = Demo::new();
        demo.open = true;
        harness(demo)
            .rect_of(&body())
            .expect("nội dung")
            .size
            .height
    };
    assert!(
        natural > 0.0 && natural < VIEWPORT.height / 2.0,
        "{natural}"
    );
    let fill = |offset: f32| {
        let mut demo = Demo::new();
        demo.open = true;
        demo.fill_height = true;
        demo.placement = Placement::TopCenter { offset };
        harness(demo)
    };
    let squeezed = [
        VIEWPORT.height,
        VIEWPORT.height + 1.0,
        VIEWPORT.height - natural / 2.0,
        1.0e9,
        f32::MAX,
    ];
    for offset in squeezed {
        let mut h = fill(offset);
        let r = h.rect_of(&body()).expect("nội dung");
        assert!(
            near(r.size.height, natural),
            "offset {offset}: {r:?}, tự nhiên {natural}"
        );
        assert!(
            near(r.origin.y + r.size.height, VIEWPORT.height),
            "offset {offset}: {r:?}"
        );
        assert_eq!(
            h.interactive_ids(),
            [action("cancel"), action("ok")],
            "offset {offset}"
        );
        assert_eq!(h.focused(), Some(action("cancel")), "offset {offset}");
        h.click(&action("ok"));
        assert_eq!(h.app().msgs, [Msg::Press("ok")], "offset {offset}");
    }
    let h = fill(100.0);
    let r = h.rect_of(&body()).expect("nội dung");
    assert!(
        near(r.origin.y, 100.0) && near(r.size.height, VIEWPORT.height - 100.0),
        "offset 100: {r:?}"
    );
    for offset in [-50.0, -1.0e9, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let h = fill(offset);
        let r = h.rect_of(&body()).expect("nội dung");
        assert!(
            r.origin.y == 0.0 && near(r.size.height, VIEWPORT.height),
            "offset {offset}: {r:?}"
        );
        assert_eq!(
            h.interactive_ids(),
            [action("cancel"), action("ok")],
            "offset {offset}"
        );
    }
}

/// `Harness::click` nhấp vào phần còn nhìn thấy của nút bị mép cửa sổ cắt (nút `y = 64..96`, cửa sổ cao 70): điểm
/// nhấp từng là `y = 80`, ngoài vùng hit-test, nên nhấp trượt.
#[test]
fn click_by_id_hits_the_visible_part_of_a_button_cut_by_the_window_edge() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.content = Content::Terminal;
    let mut h = Harness::new(demo, Size::new(400.0, 70.0));
    let ok = WidgetId::from_keys(["dialog", "body", "ok"]);
    let r = h.rect_of(&ok).expect("nút ok trong layout");
    assert!(
        r.origin.y < 70.0 && r.origin.y + r.size.height > 70.0,
        "nút bị mép dưới cắt: {r:?}"
    );
    h.click(&ok);
    assert_eq!(h.app().msgs, [Msg::Press("ok")]);
}

/// Nút nằm hoàn toàn ngoài cửa sổ: `Harness::click` báo lỗi rõ ràng thay vì nhấp vào một điểm ngoài cửa sổ.
#[test]
#[should_panic(expected = "không có phần nào nhìn thấy trong cửa sổ")]
fn click_by_id_refuses_a_button_entirely_outside_the_window() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.content = Content::Terminal;
    let mut h = Harness::new(demo, Size::new(400.0, 60.0));
    h.click(&WidgetId::from_keys(["dialog", "body", "ok"]));
}

/// Modal vô hiệu: vẫn chặn lớp dưới và giữ phạm vi focus, nhưng không phát `on_dismiss` ở đường nào; Esc bị nuốt.
/// Vô hiệu không lan xuống nội dung (như `Panel`).
#[test]
fn a_disabled_modal_blocks_but_never_dismisses() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.disabled = true;
    let mut h = harness(demo);
    assert_eq!(h.focused(), Some(action("cancel")));
    escape(&mut h);
    assert!(h.app().msgs.is_empty(), "Esc: {:?}", h.app().msgs);
    assert!(h.app().forwarded.is_empty(), "Esc không lọt ra app");
    h.click_at(Point::new(390.0, 10.0));
    assert!(h.app().msgs.is_empty(), "nhấp scrim: {:?}", h.app().msgs);
    h.click(&under());
    assert!(h.app().msgs.is_empty(), "lớp dưới: {:?}", h.app().msgs);
    h.press("Tab");
    assert_eq!(h.focused(), Some(action("ok")));
    h.press("Tab");
    assert_eq!(h.focused(), Some(action("cancel")), "vẫn vòng trong modal");
    h.key(NamedKey::Enter);
    assert_eq!(
        h.app().msgs,
        [Msg::Press("cancel")],
        "nội dung vẫn dùng được"
    );
}

/// Modal vô hiệu vẽ scrim, nền và viền khung mờ theo alpha vô hiệu.
#[test]
fn a_disabled_modal_paints_a_faded_scrim_and_frame() {
    let mut demo = Demo::new();
    demo.open = true;
    demo.disabled = true;
    let h = harness(demo);
    let theme = Theme::light();
    let all = rects(h.presented().expect("đã vẽ"));
    assert!(
        all.iter().any(|r| r.rect == rect(0.0, 0.0, 400.0, 300.0)
            && r.fill == faded(theme.colors.scrim, &theme)),
        "scrim mờ"
    );
    assert!(
        all.iter().all(|r| r.fill != theme.colors.scrim),
        "không còn scrim đậm"
    );
    let content = h.rect_of(&body()).expect("nội dung");
    let frame = all
        .iter()
        .find(|r| r.rect == content)
        .expect("có khung nội dung");
    assert_eq!(frame.fill, faded(theme.colors.surface, &theme));
    assert_eq!(
        frame.border.map(|b| b.color),
        Some(faded(theme.colors.outline, &theme))
    );
}

// ---------------------------------------------------------------------------------------------
// Hiệu năng: không dựng lại thừa
// ---------------------------------------------------------------------------------------------

#[test]
fn opening_and_closing_cost_one_view_each() {
    let mut h = harness(Demo::new());
    let base = h.view_count();
    h.post([Msg::Open]);
    assert_eq!(h.view_count(), base + 1);
    escape(&mut h);
    assert_eq!(h.view_count(), base + 2);
}

// ---------------------------------------------------------------------------------------------
// Golden
// ---------------------------------------------------------------------------------------------

fn confirm(dark: bool) -> Harness<Demo> {
    let mut demo = Demo::new();
    demo.open = true;
    demo.dark = dark;
    harness(demo)
}

fn palette(dark: bool) -> Harness<Demo> {
    let mut demo = Demo::new();
    demo.open = true;
    demo.dark = dark;
    demo.content = Content::Palette;
    demo.placement = Placement::TopCenter { offset: 48.0 };
    demo.width = Some(Length::Fixed(320.0));
    harness(demo)
}

fn check_golden(h: &Harness<Demo>, name: &str) {
    assert_clean(h, name);
    assert_golden(
        golden_path(name),
        &dump_display_list(h.presented().expect("đã vẽ")),
    );
}

#[test]
fn golden_confirm_light() {
    check_golden(&confirm(false), "confirm_light");
}

#[test]
fn golden_confirm_dark() {
    check_golden(&confirm(true), "confirm_dark");
}

#[test]
fn golden_palette_light() {
    check_golden(&palette(false), "palette_light");
}

#[test]
fn golden_palette_dark() {
    check_golden(&palette(true), "palette_dark");
}

// ---------------------------------------------------------------------------------------------
// Bench (in, không assert thời gian)
// ---------------------------------------------------------------------------------------------

/// Ứng dụng giả cỡ ~`rows * 3` widget bên dưới; modal đóng/mở bằng `Open`/`Close`.
struct Bench {
    rows: usize,
    open: bool,
    ticks: usize,
}

#[derive(Debug, Clone, PartialEq)]
enum BenchMsg {
    Open,
    Close,
    Tick,
}

impl Ui for Bench {
    type Msg = BenchMsg;

    fn update(&mut self, msg: BenchMsg) {
        match msg {
            BenchMsg::Open => self.open = true,
            BenchMsg::Close => self.open = false,
            BenchMsg::Tick => self.ticks += 1,
        }
    }

    fn view(&self) -> Element<BenchMsg> {
        let rows = (0..self.rows)
            .map(|i| {
                Element::row(vec![
                    Element::label(format!("Hàng {i}")),
                    Element::button("Nút", BenchMsg::Tick).with_key(format!("b{i}")),
                ])
                .with_key(format!("r{i}"))
            })
            .collect();
        let mut layers = vec![Element::column(rows).fill().with_key("main")];
        if self.open {
            layers.push(
                Element::modal(
                    Modal::new(
                        Element::column(vec![
                            Element::label("Xoá tệp này?"),
                            Element::row(vec![
                                Element::button("Huỷ", BenchMsg::Close).with_key("cancel"),
                                Element::button("Xoá", BenchMsg::Close).with_key("ok"),
                            ]),
                        ])
                        .padding(Insets::all(16.0)),
                    )
                    .width(Length::Fixed(240.0))
                    .on_dismiss(BenchMsg::Close),
                )
                .with_key("dialog"),
            );
        }
        Element::stack(layers)
    }
}

fn percentile(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

/// p50 và p95 (µs) của các mẫu.
fn summary(mut samples: Vec<f64>) -> (f64, f64) {
    samples.sort_by(f64::total_cmp);
    (percentile(&samples, 0.5), percentile(&samples, 0.95))
}

/// Đo hai biến thể XEN KẼ (A, B, A, B...) để tải máy và bộ nhớ đệm ảnh hưởng đều cho cả hai; trả (A, B).
fn measure_ab(
    iterations: usize,
    mut a: impl FnMut(),
    mut b: impl FnMut(),
) -> ((f64, f64), (f64, f64)) {
    for _ in 0..10 {
        a();
        b();
    }
    let (mut ta, mut tb) = (Vec::new(), Vec::new());
    for _ in 0..iterations {
        let t = Instant::now();
        a();
        ta.push(t.elapsed().as_secs_f64() * 1e6);
        let t = Instant::now();
        b();
        tb.push(t.elapsed().as_secs_f64() * 1e6);
    }
    (summary(ta), summary(tb))
}

/// Chi phí của modal trên cây nền cỡ 100 / 1.000 / 3.000 hàng (300 / 3.000 / 9.000 widget). Mỗi khung là
/// `view + reconcile + layout + chỉ mục input + settle_overlays + paint`; rê chuột là hit-test và đồng bộ hover.
/// Mỗi cặp (modal đóng, modal mở) đo xen kẽ. Chỉ in (µs): p50 / p95. Không đặt ngưỡng.
#[test]
#[ignore = "bench: chạy --release --ignored --nocapture"]
fn modal_bench() {
    println!("modal_bench (µs, p50 / p95; cây nền = hàng x 3 widget; mỗi cặp đo xen kẽ)");
    for (rows, iterations) in [(100usize, 300usize), (1_000, 100), (3_000, 40)] {
        let new = |open: bool| {
            Harness::new(
                Bench {
                    rows,
                    open,
                    ticks: 0,
                },
                VIEWPORT,
            )
        };
        let (mut closed, mut open) = (new(false), new(true));
        let (c, o) = measure_ab(
            iterations,
            || {
                closed.post([BenchMsg::Tick]);
            },
            || {
                open.post([BenchMsg::Tick]);
            },
        );
        // Đóng/mở: một khung có đổi modal so với một khung không đổi, cùng cây nền.
        let (mut still, mut toggle) = (new(false), new(false));
        let mut flip = false;
        let (s, t) = measure_ab(
            iterations,
            || {
                still.post([BenchMsg::Tick]);
            },
            || {
                flip = !flip;
                toggle.post([if flip {
                    BenchMsg::Open
                } else {
                    BenchMsg::Close
                }]);
            },
        );
        let (mut moves_closed, mut moves_open) = (new(false), new(true));
        let (mut x1, mut x2) = (0.0f32, 0.0f32);
        let (mc, mo) = measure_ab(
            iterations * 10,
            || {
                x1 = (x1 + 7.0) % 380.0;
                moves_closed.hover(Point::new(x1, 20.0));
            },
            || {
                x2 = (x2 + 7.0) % 380.0;
                moves_open.hover(Point::new(x2, 20.0));
            },
        );
        println!(
            "  {rows:>5} hàng | khung: đóng {:>9.1} / {:>9.1}  mở {:>9.1} / {:>9.1} | không đổi {:>9.1} / {:>9.1}  đóng↔mở {:>9.1} / {:>9.1} | rê chuột: đóng {:>7.1} / {:>7.1}  mở {:>7.1} / {:>7.1}",
            c.0, c.1, o.0, o.1, s.0, s.1, t.0, t.1, mc.0, mc.1, mo.0, mo.1
        );
    }
}
