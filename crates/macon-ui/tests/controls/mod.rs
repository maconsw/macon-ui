//! Phần dùng chung của test các widget biểu mẫu (U-FORMS): cảnh vẽ, golden, tương phản và một app thử quanh một widget.

#![allow(dead_code, reason = "mỗi tệp test chỉ dùng một phần")]

use std::fmt::Debug;
use std::path::PathBuf;

use macon_ui::app::UiCx;
use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::display_list::{DisplayList, Primitive, RectPrimitive, TextPrimitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::WidgetId;
use macon_ui::layouts::{
    Align, FixedAdvanceMeasure, Insets, LayoutInput, LayoutNode, LayoutTree, layout,
};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{EventFlow, Ui, UiRuntime};
use macon_ui::styles::{WCAG_AA_NON_TEXT, audit_text_contrast, contrast_ratio};
use macon_ui::testing::{
    Harness, assert_golden, audit_targets, audit_text_sizes, dump_display_list,
};
use macon_ui::themes::Theme;
use macon_ui::widgets::modal::Modal;

/// Cây không phát thông điệp nào, cho test layout và vẽ.
pub type El = Element<()>;

pub const SURFACES: [SurfaceRole; 5] = [
    SurfaceRole::Background,
    SurfaceRole::Surface,
    SurfaceRole::SurfaceVariant,
    SurfaceRole::Primary,
    SurfaceRole::Selection,
];

pub const SCALES: [f32; 7] = [1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 3.0];

/// Node của `widget` trong một cột không kéo giãn con.
pub fn lay(widget: El) -> LayoutNode {
    let root = El::column(vec![widget]).align(Align::Start);
    Scene::new(root, (300.0, 200.0), 1.0, Theme::light())
        .tree
        .nodes()[1]
        .clone()
}

/// Cây đã layout cùng runtime của nó.
pub struct Scene {
    root: El,
    pub tree: LayoutTree,
    runtime: UiRuntime,
    pub theme: Theme,
    scale: f32,
}

impl Scene {
    pub fn new(root: El, size: (f32, f32), scale: f32, theme: Theme) -> Self {
        let mut runtime = UiRuntime::new();
        runtime.reconcile(&root).expect("cây hợp lệ");
        let input = LayoutInput::new(Size::new(size.0, size.1), scale, &theme);
        let tree = layout(&root, &input, &mut FixedAdvanceMeasure::new(0.5), &runtime);
        Self {
            tree: tree.expect("layout"),
            root,
            runtime,
            theme,
            scale,
        }
    }

    /// Id của các node loại `tag`, theo thứ tự cây.
    pub fn ids(&self, tag: &str) -> Vec<WidgetId> {
        let nodes = self.tree.nodes().iter().filter(|n| n.tag == tag);
        nodes.map(|n| n.id.clone()).collect()
    }

    /// Trạng thái con trỏ của node thứ `i` loại `tag`: 0 thường, 1 hover, 2 nhấn (kèm hover), như chuột thật.
    pub fn pointer(&mut self, tag: &str, i: usize, state: usize) {
        let id = self.ids(tag).swap_remove(i);
        let widget = self.runtime.state_mut(&id).expect("widget");
        widget.hovered = state >= 1;
        widget.pressed = state == 2;
    }

    pub fn paint(&self, focused: Option<&WidgetId>) -> DisplayList {
        let input = PaintInput::new(&self.theme, self.scale)
            .with_focused(focused)
            .with_window_focused(true);
        paint(&self.root, &self.tree, &self.runtime, &input).expect("vẽ")
    }

    /// So golden `tests/golden/<path>.txt` sau khi kiểm tương phản (chữ mờ của phần vô hiệu được miễn, WCAG 1.4.3) và cỡ chữ.
    #[track_caller]
    pub fn golden(&self, path: &str, focused: Option<&WidgetId>) {
        let list = self.paint(focused);
        let mut issues = audit_text_contrast(&list, self.theme.colors.background);
        issues.retain(|issue| issue.fg.a >= 1.0);
        assert!(issues.is_empty(), "{path}: {issues:#?}");
        assert!(audit_text_sizes(&list, 12.0).is_empty(), "{path}");
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("tests/golden")
            .join(format!("{path}.txt"));
        assert_golden(file, &dump_display_list(&list));
    }
}

/// Các rect và chữ vẽ ra, kể cả trong nhóm clip.
pub fn drawn(list: &DisplayList) -> (Vec<RectPrimitive>, Vec<TextPrimitive>) {
    let (mut rects, mut texts) = (Vec::new(), Vec::new());
    for primitive in list.iter() {
        match primitive {
            Primitive::Clip(group) => {
                let (r, t) = drawn(group.content());
                rects.extend(r);
                texts.extend(t);
            }
            Primitive::Rect(r) => rects.push(r.clone()),
            Primitive::Text(t) => texts.push(t.clone()),
            _ => {}
        }
    }
    (rects, texts)
}

/// Một `widget` trên nền `surface` ở trạng thái con trỏ `pointer` (của node đầu loại `tag`): màu nền và các rect của riêng nó.
pub fn alone(
    widget: El,
    tag: &str,
    surface: SurfaceRole,
    theme: Theme,
    pointer: usize,
) -> (Color, Vec<RectPrimitive>) {
    let root = El::column(vec![widget]).surface(surface);
    let mut scene = Scene::new(root, (200.0, 100.0), 1.0, theme);
    scene.pointer(tag, 0, pointer);
    let (mut rects, _) = drawn(&scene.paint(None));
    let own = rects.split_off(2); // nền gốc, nền cột
    (rects[1].fill, own)
}

/// `a` và `b` khác nhau ít nhất 3:1 (WCAG 1.4.11).
#[track_caller]
pub fn check_contrast(a: Color, b: Color, what: &str) {
    let ratio = contrast_ratio(a, b);
    assert!(ratio >= WCAG_AA_NON_TEXT, "{what}: {ratio}");
}

/// Mọi cạnh của `rect` nằm trên lưới pixel vật lý.
#[track_caller]
pub fn assert_on_grid(rect: Rect, scale: f32) {
    let (at, size) = (rect.origin, rect.size);
    for edge in [at.x, at.y, at.x + size.width, at.y + size.height] {
        let px = edge * scale;
        assert!((px - px.round()).abs() < 1e-2, "tỉ lệ {scale}: {rect:?}");
    }
}

// ---- App thử ----

#[derive(Debug, Clone, PartialEq)]
pub enum Msg<M> {
    /// Thông điệp của widget đang thử.
    Widget(M),
    Other,
    Disable,
    OpenModal,
}

/// Một widget (khoá `box`) giữa hai nút, trong cột `form`. App giữ giá trị `value`.
pub struct App<V, M> {
    pub value: V,
    pub log: Vec<M>,
    view: fn(&V) -> Element<Msg<M>>,
    update: fn(&mut V, M),
    disabled: bool,
    modal: bool,
    /// Số `TextInput` lọt tới app.
    pub leaked: usize,
}

impl<V: 'static, M: Debug + Clone + PartialEq + Send + Sync + 'static> Ui for App<V, M> {
    type Msg = Msg<M>;

    fn update(&mut self, msg: Msg<M>) {
        match msg {
            Msg::Widget(m) => {
                self.log.push(m.clone());
                (self.update)(&mut self.value, m);
            }
            Msg::Other => {}
            Msg::Disable => self.disabled = true,
            Msg::OpenModal => self.modal = true,
        }
    }

    fn view(&self) -> Element<Msg<M>> {
        let form = Element::column(vec![
            Element::button("Trước", Msg::Other).with_key("before"),
            (self.view)(&self.value)
                .with_key("box")
                .disabled(self.disabled),
            Element::button("Sau", Msg::Other).with_key("after"),
        ])
        .align(Align::Start)
        .gap(8.0)
        .padding(Insets::all(8.0))
        .with_key("form");
        let mut layers = vec![form];
        if self.modal {
            layers.push(Element::modal(Modal::new(Element::label("Hộp thoại"))));
        }
        Element::stack(layers)
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, _cx: &mut UiCx<'_>) -> EventFlow {
        self.leaked += usize::from(matches!(event, PlatformEvent::TextInput(_)));
        EventFlow::Continue
    }
}

pub fn start<V: 'static, M: Debug + Clone + PartialEq + Send + Sync + 'static>(
    value: V,
    view: fn(&V) -> Element<Msg<M>>,
    update: fn(&mut V, M),
) -> Harness<App<V, M>> {
    let app = App {
        value,
        log: Vec::new(),
        view,
        update,
        disabled: false,
        modal: false,
        leaked: 0,
    };
    Harness::new(app, Size::new(300.0, 300.0))
}

pub fn id(key: &'static str) -> WidgetId {
    WidgetId::from_keys(["form", key])
}

pub fn area<A: Ui<Msg: Clone>>(h: &Harness<A>) -> Rect {
    h.rect_of(&id("box")).expect("widget")
}

/// Điểm cách góc trái trên của widget `(x, y)`.
pub fn at<A: Ui<Msg: Clone>>(h: &Harness<A>, x: f32, y: f32) -> Point {
    let area = area(h);
    Point::new(area.origin.x + x, area.origin.y + y)
}

pub fn button(state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    }
}

/// Lần nhấn (hay lần lặp) của một phím có tên.
pub fn key(key: NamedKey, repeat: bool) -> PlatformEvent {
    PlatformEvent::key(
        Key::Named(key),
        ButtonState::Pressed,
        repeat,
        Modifiers::default(),
    )
}

/// Focus widget bằng Tab.
#[track_caller]
pub fn focus<A: Ui<Msg: Clone>>(h: &mut Harness<A>) {
    h.press("Tab").press("Tab");
    assert_eq!(h.focused(), Some(id("box")));
}

/// Các vùng bấm đủ 24 dp (WCAG 2.5.8).
#[track_caller]
pub fn assert_targets<A: Ui<Msg: Clone>>(h: &Harness<A>) {
    let issues = audit_targets(h.ui_app(), &h.interactive_ids(), 24.0);
    assert!(issues.is_empty(), "{issues:#?}");
}
