//! Mô hình tham chiếu ngẫu nhiên của U-VIRTUAL-LIST: cùng dữ liệu, cùng kịch bản, một app dùng `ListView`, một app dùng
//! `VirtualList`. `ListView` dựng mọi hàng nên nó là đáp án: mọi thứ người dùng thấy và app nhận phải bằng nhau.
//!
//! Sau **mỗi** sự kiện: số lần gọi `view`, số lần áp cây và layout của khung (nhiều nhất hai), số lời gọi `row`. Sau mỗi thao
//! tác: thông điệp, hàng hoạt động, focus, số lần nhấp, cuộn (độ lệch, độ lệch lớn nhất, con trượt), các widget với tới được,
//! hộp của mọi hàng giao vùng nhìn, **danh sách vẽ** của khung (trong cửa sổ), số vòng focus. PRNG xorshift tự viết, hạt cố định.
//!
//! Lệch có chủ ý không sinh trong kịch bản (có test riêng ở `tests/virtual_list.rs`): khoá trùng ngoài các hàng được dựng;
//! chuỗi nhấp đúp trên hàng đã ra khỏi vùng nhìn rồi quay lại trong hạn nhấp đúp.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::display_list::{ClipShape, DisplayList, Primitive};
use macon_ui::engine::geometry::{Color, Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key as InputKey, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{LayoutNode, Length, ScrollInfo};
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::themes::Theme;
use macon_ui::widgets::list::{ListHeader, ListItem, ListSection, ListView};
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualRow};

/// Chiều cao hàng của `ListView` (`controls.list_row_height` của theme).
const ROW: f32 = 28.0;
/// Hạt và số thao tác mỗi hạt (cố định: cùng kết quả mỗi lần chạy).
const SEEDS: u64 = 160;
const OPS: usize = 50;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<T: Copy>(&mut self, options: &[T]) -> T {
        options[self.below(options.len())]
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Select(String),
    Activate(String),
    Toggle(String),
    Button,
    Close,
}

/// Một nhóm: có tiêu đề (thu được, có thể không có `on_toggle`) hay không.
#[derive(Debug, Clone)]
struct Group {
    key: String,
    titled: bool,
    collapsed: bool,
    toggles: bool,
    items: Vec<String>,
}

/// Hàng phẳng mà người dùng thấy.
#[derive(Debug, Clone)]
enum Row {
    Header {
        key: String,
        collapsed: bool,
        toggles: bool,
    },
    Item {
        key: String,
        header: Option<usize>,
    },
}

impl Row {
    fn key(&self) -> &str {
        match self {
            Self::Header { key, .. } | Self::Item { key, .. } => key,
        }
    }
}

fn rows_of(groups: &[Group]) -> Vec<Row> {
    let mut rows = Vec::new();
    for group in groups {
        let header = group.titled.then_some(rows.len());
        if group.titled {
            rows.push(Row::Header {
                key: group.key.clone(),
                collapsed: group.collapsed,
                toggles: group.toggles,
            });
            if group.collapsed {
                continue;
            }
        }
        rows.extend(group.items.iter().map(|key| Row::Item {
            key: key.clone(),
            header,
        }));
    }
    rows
}

#[derive(Clone)]
struct App {
    /// `true`: `VirtualList`; `false`: `ListView`.
    lazy: bool,
    groups: Vec<Group>,
    selected: Option<String>,
    overscan: usize,
    index_of: bool,
    view_h: f32,
    modal: bool,
    log: Vec<Msg>,
}

impl App {
    fn item(&self, key: &str) -> ListItem<Msg> {
        item(key, self.selected.as_deref())
    }

    fn list_view(&self) -> Element<Msg> {
        let sections = self
            .groups
            .iter()
            .map(|group| {
                let items = group.items.iter().map(|key| self.item(key)).collect();
                let mut section = ListSection::new(group.key.as_str(), items);
                if group.titled {
                    section = section
                        .title(format!("Nhóm {}", group.key))
                        .collapsed(group.collapsed);
                }
                if group.titled && group.toggles {
                    section = section.on_toggle(Msg::Toggle(group.key.clone()));
                }
                section
            })
            .collect();
        Element::list(ListView::new(sections))
    }

    fn virtual_list(&self) -> Element<Msg> {
        let rows = Arc::new(rows_of(&self.groups));
        let first = rows
            .iter()
            .position(|row| Some(row.key()) == self.selected.as_deref());
        let (keys, find) = (Arc::clone(&rows), Arc::clone(&rows));
        let selected = self.selected.clone();
        let mut list = VirtualList::new(
            rows.len(),
            RowHeight::Fixed(ROW),
            move |i| Key::new(keys[i].key()),
            move |i| match &rows[i] {
                Row::Header {
                    key,
                    collapsed,
                    toggles,
                } => {
                    let mut header =
                        ListHeader::new(key.as_str(), format!("Nhóm {key}")).collapsed(*collapsed);
                    if *toggles {
                        header = header.on_toggle(Msg::Toggle(key.clone()));
                    }
                    VirtualRow::Header(header)
                }
                Row::Item { key, header } => VirtualRow::Item {
                    item: item(key, selected.as_deref()),
                    header: *header,
                },
            },
        )
        .overscan(self.overscan)
        .first_selected(first);
        if self.index_of {
            list = list.index_of(move |key| find.iter().position(|row| row.key() == key.as_str()));
        }
        Element::virtual_list(list)
    }
}

fn item(key: &str, selected: Option<&str>) -> ListItem<Msg> {
    ListItem::new(key, format!("Mục {key}"), Msg::Select(key.to_owned()))
        .selected(selected == Some(key))
        .on_activate(Msg::Activate(key.to_owned()))
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match &msg {
            Msg::Select(key) => self.selected = Some(key.clone()),
            Msg::Toggle(key) => {
                if let Some(group) = self.groups.iter_mut().find(|g| g.key == *key) {
                    group.collapsed = !group.collapsed;
                }
            }
            Msg::Close => self.modal = false,
            Msg::Activate(_) | Msg::Button => {}
        }
        self.log.push(msg);
    }

    fn view(&self) -> Element<Msg> {
        let list = if self.lazy {
            self.virtual_list()
        } else {
            self.list_view()
        };
        let base = Element::column(vec![
            Element::button("Trước", Msg::Button).with_key("before"),
            Element::scroll_view(vec![list.with_key("list")])
                .with_key("sv")
                .width(Length::Fixed(240.0))
                .height(Length::Fixed(self.view_h))
                .surface(SurfaceRole::Surface),
            Element::button("Sau", Msg::Button).with_key("after"),
        ])
        .with_key("main")
        .height(Length::Fill(1.0));
        let mut layers = vec![base];
        if self.modal {
            let body = Element::column(vec![Element::button("Ok", Msg::Close).with_key("ok")])
                .with_key("body");
            let modal = Modal::new(body).on_dismiss(Msg::Close);
            layers.push(Element::modal(modal).with_key("dialog"));
        }
        Element::stack(layers)
    }
}

fn scroll_id() -> WidgetId {
    WidgetId::from_keys(["main", "sv"])
}

fn list_id() -> WidgetId {
    WidgetId::from_keys(["main", "sv", "list"])
}

fn centre(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

// Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
#[allow(clippy::field_reassign_with_default)]
fn modifiers(shift: bool) -> Modifiers {
    let mut modifiers = Modifiers::default();
    modifiers.shift = shift;
    modifiers
}

fn key_event(key: NamedKey, state: ButtonState, repeat: bool, shift: bool) -> PlatformEvent {
    let modifiers = modifiers(shift);
    PlatformEvent::key(InputKey::Named(key), state, repeat, modifiers)
}

fn button(state: ButtonState, position: Point) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position,
    }
}

/// Số lần mỗi ô (nhóm thao tác × kết quả quan sát được) xảy ra.
type Coverage = BTreeMap<(&'static str, &'static str), usize>;

/// Mọi ô mà kịch bản ngẫu nhiên **phải** chạm tới. `far`: hàng hoạt động không có node lúc nhấn phím.
const EXPECTED: &[(&str, &str)] = &[
    ("ArrowUp", "moves"),
    ("ArrowUp", "stays"),
    ("ArrowUp", "far"),
    ("ArrowDown", "moves"),
    ("ArrowDown", "stays"),
    ("ArrowDown", "far"),
    ("Home", "moves"),
    ("Home", "stays"),
    ("Home", "far"),
    ("End", "moves"),
    ("End", "stays"),
    ("End", "far"),
    ("Enter", "sends"),
    ("Enter", "stays"),
    ("Enter", "far"),
    ("Space", "sends"),
    ("Space", "stays"),
    ("Space", "far"),
    ("ArrowLeft", "moves and sends"),
    ("ArrowLeft", "sends"),
    ("ArrowLeft", "stays"),
    ("ArrowLeft", "far"),
    ("ArrowRight", "sends"),
    ("ArrowRight", "stays"),
    ("ArrowRight", "far"),
    ("key", "repeats"),
    ("click", "item"),
    ("click", "double"),
    ("click", "header"),
    ("click", "released on another row"),
    ("wheel", "new rows"),
    ("wheel", "same rows"),
    ("wheel", "at an edge"),
    ("wheel", "while a row is pressed"),
    ("thumb", "new rows"),
    ("tab", "enters the list"),
    ("tab", "leaves the list"),
    ("data", "insert"),
    ("data", "remove"),
    ("data", "remove the active row"),
    ("data", "move the active row"),
    ("data", "toggle"),
    ("data", "select"),
    ("data", "empty"),
    ("data", "refill"),
    ("data", "key scan"),
    ("window", "resize"),
    ("modal", "opens"),
    ("modal", "closes"),
    ("frame", "rows filled by a relayout"),
    ("frame", "two applies"),
];

/// Hai app chạy cùng kịch bản.
struct Pair {
    full: Harness<App>,
    lazy: Harness<App>,
    coverage: Coverage,
    window: Size,
    next_key: usize,
    when: String,
}

impl Pair {
    fn new(seed: u64, rng: &mut Rng) -> Self {
        let mut next_key = 0;
        let groups = (0..1 + rng.below(4))
            .map(|g| {
                let titled = rng.chance(60);
                let items = (0..rng.below(24))
                    .map(|_| {
                        next_key += 1;
                        format!("k{next_key}")
                    })
                    .collect();
                Group {
                    key: format!("g{g}"),
                    titled,
                    collapsed: titled && rng.chance(20),
                    toggles: rng.chance(70),
                    items,
                }
            })
            .collect();
        let app = App {
            lazy: false,
            groups,
            selected: None,
            overscan: rng.below(5),
            index_of: rng.chance(50),
            view_h: rng.pick(&[98.0, 140.0, 196.0]),
            modal: false,
            log: Vec::new(),
        };
        let window = Size::new(300.0, 360.0);
        let scale = rng.pick(&[1.0, 1.0, 1.25, 1.5, 2.0]);
        let start = |app: App| Harness::builder(app, window).scale(scale).start();
        let mut pair = Self {
            full: start(app.clone()),
            lazy: start(App { lazy: true, ..app }),
            coverage: Coverage::new(),
            window,
            next_key,
            when: format!("hạt {seed}, mở đầu"),
        };
        pair.frame_bounds();
        pair.compare();
        pair
    }

    fn saw(&mut self, group: &'static str, what: &'static str) {
        *self.coverage.entry((group, what)).or_default() += 1;
    }

    /// Giao một sự kiện cho cả hai app (mỗi app vẽ khung của nó nếu cần).
    fn send(&mut self, event: PlatformEvent) {
        self.full.send(event.clone());
        self.lazy.send(event);
        self.frame_bounds();
    }

    /// Sửa dữ liệu của cả hai app rồi vẽ.
    fn edit(&mut self, f: impl Fn(&mut App)) {
        f(self.full.app_mut());
        f(self.lazy.app_mut());
        self.full.render();
        self.lazy.render();
        self.frame_bounds();
        if self.lazy.ui_app().frame_stats().virtual_key_scans > 0 {
            self.saw("data", "key scan");
        }
    }

    /// Bộ đếm của khung gần nhất của danh sách ảo: nhiều nhất hai lần áp và hai lượt layout, `row` chỉ cho các hàng được dựng
    /// (và hàng hoạt động), số hàng có node bị chặn; `view` được gọi đúng như với `ListView`.
    fn frame_bounds(&mut self) {
        let when = &self.when;
        for h in [&self.full, &self.lazy] {
            assert_eq!(h.ui_app().last_error(), None, "{when}");
        }
        assert_eq!(
            self.full.view_count(),
            self.lazy.view_count(),
            "{when}: view_count"
        );
        let stats = self.lazy.ui_app().frame_stats();
        assert!(stats.applies <= 2, "{when}: {stats:?}");
        assert!(stats.layout_passes <= 2, "{when}: {stats:?}");
        let overscan = self.lazy.app().overscan.max(1);
        let bound = (self.window.height / ROW).ceil() as usize + 3 + 2 * overscan;
        // Enter/Space/←/→ đọc hàng hoạt động, ← đọc thêm tiêu đề của nó.
        let calls = stats.applies as usize * bound + 4;
        assert!(stats.row_calls as usize <= calls, "{when}: {stats:?}");
        let built = self.built().len();
        assert!(built <= bound, "{when}: {built} hàng có node > {bound}");
        if stats.rebuilds == 0 && stats.applies == 1 {
            self.saw("frame", "rows filled by a relayout");
            assert_eq!(stats.virtual_key_scans, 0, "{}", self.when);
        }
        if stats.applies == 2 {
            self.saw("frame", "two applies");
        }
    }

    /// Khoá các hàng có node của danh sách ảo.
    fn built(&self) -> Vec<WidgetId> {
        rows(&self.lazy).map(|node| node.id.clone()).collect()
    }

    fn scroll(&self) -> ScrollInfo {
        self.full
            .layout()
            .get(&scroll_id())
            .and_then(|node| node.scroll)
            .expect("sv cuộn được")
    }

    fn compare(&mut self) {
        let when = &self.when;
        let (full, lazy) = (&self.full, &self.lazy);
        assert_eq!(full.app().log, lazy.app().log, "{when}: thông điệp");
        assert_eq!(active(full), active(lazy), "{when}: hàng hoạt động");
        assert_eq!(full.focused(), lazy.focused(), "{when}: focus");
        assert_eq!(full.click_count(), lazy.click_count(), "{when}: số nhấp");
        let scroll = |h: &Harness<App>| h.layout().get(&scroll_id()).and_then(|n| n.scroll);
        assert_eq!(scroll(full), scroll(lazy), "{when}: cuộn");
        assert_eq!(
            full.interactive_ids(),
            lazy.interactive_ids(),
            "{when}: widget với tới được"
        );
        assert_eq!(visible_rows(full), visible_rows(lazy), "{when}: hộp hàng");
        let focused = full.focused().is_some();
        let window = self.full.layout().nodes()[0].rect;
        let full_list = commands(self.full.render(), window);
        let lazy_list = commands(self.lazy.render(), window);
        assert_eq!(full_list, lazy_list, "{when}: danh sách vẽ khác nhau");
        let rings = rings(&lazy_list, Theme::light().colors.focus_ring);
        assert!(
            rings <= usize::from(focused),
            "{when}: {rings} vòng focus, focus: {focused}"
        );
    }
}

fn active(h: &Harness<App>) -> Option<String> {
    h.ui_app()
        .runtime()
        .state(&list_id())
        .and_then(|state| state.active_item.as_ref())
        .map(|key| key.as_str().to_owned())
}

fn rows(h: &Harness<App>) -> impl Iterator<Item = &LayoutNode> {
    h.layout()
        .nodes()
        .iter()
        .filter(|node| node.tag == "list_entry")
}

/// Hộp của mọi hàng giao vùng nhìn (clip của danh sách, trong cửa sổ).
fn visible_rows(h: &Harness<App>) -> Vec<(WidgetId, Rect)> {
    let window = h.layout().nodes()[0].rect;
    rows(h)
        .filter(|node| {
            let clip = node.clip.unwrap_or(window);
            let top = clip.origin.y.max(window.origin.y);
            let end = (clip.origin.y + clip.size.height).min(window.origin.y + window.size.height);
            node.rect.origin.y < end && node.rect.origin.y + node.rect.size.height > top
        })
        .map(|node| (node.id.clone(), node.rect))
        .collect()
}

/// Phần chung của hai hộp (`None`: rỗng).
fn overlap(a: Rect, b: Rect) -> Option<Rect> {
    let x = a.origin.x.max(b.origin.x);
    let y = a.origin.y.max(b.origin.y);
    let right = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let end = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    (right > x && end > y).then(|| Rect::new(Point::new(x, y), Size::new(right - x, end - y)))
}

/// Lệnh vẽ theo thứ tự, kèm clip hiệu lực, bỏ lệnh nằm hẳn ngoài cửa sổ: `ListView` vẽ cả hàng nằm trong `ScrollView` mà
/// dưới mép cửa sổ, danh sách ảo không dựng chúng; không ai thấy chúng.
fn commands(list: &DisplayList, clip: Rect) -> Vec<(Rect, Primitive)> {
    let mut out = Vec::new();
    for primitive in list.iter() {
        match primitive {
            Primitive::Clip(group) => {
                let ClipShape::Rect(shape) = *group.shape() else {
                    panic!("cây thử không có clip bo góc");
                };
                if let Some(clip) = overlap(shape, clip) {
                    out.extend(commands(group.content(), clip));
                }
            }
            Primitive::Rect(r) if overlap(r.rect, clip).is_none() => {}
            other => out.push((clip, other.clone())),
        }
    }
    out
}

fn rings(list: &[(Rect, Primitive)], color: Color) -> usize {
    list.iter()
        .filter(|(_, p)| match p {
            Primitive::Rect(r) => r.border.as_ref().is_some_and(|b| b.color == color),
            _ => false,
        })
        .count()
}

fn name(key: NamedKey) -> &'static str {
    match key {
        NamedKey::ArrowUp => "ArrowUp",
        NamedKey::ArrowDown => "ArrowDown",
        NamedKey::Home => "Home",
        NamedKey::End => "End",
        NamedKey::Enter => "Enter",
        NamedKey::Space => "Space",
        NamedKey::ArrowLeft => "ArrowLeft",
        NamedKey::ArrowRight => "ArrowRight",
        _ => unreachable!("phím ngoài tập thử"),
    }
}

impl Pair {
    fn list_focused(&self) -> bool {
        self.full.focused() == Some(list_id())
    }

    fn key(&mut self, rng: &mut Rng) {
        let key = rng.pick(&[
            NamedKey::ArrowUp,
            NamedKey::ArrowUp,
            NamedKey::ArrowDown,
            NamedKey::ArrowDown,
            NamedKey::Home,
            NamedKey::End,
            NamedKey::Enter,
            NamedKey::Space,
            NamedKey::ArrowLeft,
            NamedKey::ArrowRight,
        ]);
        self.when = format!("{}: {key:?}", self.when);
        let before = active(&self.full);
        let sent = self.full.app().log.len();
        let far = before.as_ref().is_some_and(|k| {
            let id = list_id().keyed_child(Key::new(k.as_str()));
            self.lazy.rect_of(&id).is_none()
        });
        let repeats = if rng.chance(30) { 1 + rng.below(8) } else { 0 };
        self.send(key_event(key, ButtonState::Pressed, false, false));
        let moved = active(&self.full) != before;
        let sends = self.full.app().log.len() > sent;
        let what = match (moved, sends) {
            (true, true) => "moves and sends",
            (true, false) => "moves",
            (false, true) => "sends",
            (false, false) => "stays",
        };
        self.saw(name(key), what);
        if far {
            self.saw(name(key), "far");
        }
        for _ in 0..repeats {
            self.send(key_event(key, ButtonState::Pressed, true, false));
            self.saw("key", "repeats");
        }
        self.send(key_event(key, ButtonState::Released, false, false));
    }

    /// Một điểm trong phần thấy được của một hàng bất kỳ, nếu có.
    fn visible_row(&self, rng: &mut Rng) -> Option<(WidgetId, Point)> {
        let visible = visible_rows(&self.full);
        let reachable = self.full.interactive_ids();
        let (id, row) = visible.get(rng.below(visible.len()))?;
        if !reachable.contains(id) {
            return None;
        }
        let nodes = self.full.layout().nodes();
        let window = nodes[0].rect;
        let view = self.full.layout().get(id)?.clip.unwrap_or(window);
        let top = row.origin.y.max(view.origin.y).max(window.origin.y);
        let end = [*row, view, window]
            .map(|r| r.origin.y + r.size.height)
            .into_iter()
            .fold(f32::MAX, f32::min);
        Some((id.clone(), Point::new(centre(*row).x, (top + end) / 2.0)))
    }

    fn click(&mut self, rng: &mut Rng) {
        let Some((id, at)) = self.visible_row(rng) else {
            return;
        };
        self.when = format!("{}: nhấp {id}", self.when);
        self.send(PlatformEvent::PointerMoved { position: at });
        self.send(button(ButtonState::Pressed, at));
        match rng.below(6) {
            0 => {
                // Nhả trên hàng khác: không phải một cú nhấp.
                let (other, to) = self.visible_row(rng).expect("có hàng");
                self.send(PlatformEvent::PointerMoved { position: to });
                self.send(button(ButtonState::Released, to));
                if other != id {
                    self.saw("click", "released on another row");
                }
            }
            1 => {
                // Con lăn khi đang nhấn: hàng có thể rời vùng nhìn trước khi nhả.
                let lines = rng.pick(&[-20.0, -4.0, -1.0, 2.0, 20.0]);
                self.full.scroll_at(at, lines);
                self.lazy.scroll_at(at, lines);
                self.frame_bounds();
                self.send(button(ButtonState::Released, at));
                self.saw("wheel", "while a row is pressed");
            }
            n => {
                self.send(button(ButtonState::Released, at));
                let header = self
                    .full
                    .app()
                    .groups
                    .iter()
                    .any(|g| id == list_id().keyed_child(Key::new(g.key.as_str())));
                self.saw("click", if header { "header" } else { "item" });
                if n == 2 && !header {
                    for h in [&mut self.full, &mut self.lazy] {
                        h.advance(Duration::from_millis(50));
                    }
                    self.send(button(ButtonState::Pressed, at));
                    self.send(button(ButtonState::Released, at));
                    self.saw("click", "double");
                }
            }
        }
        // Hết hạn nhấp đúp: chuỗi nhấp không vắt sang thao tác sau.
        for h in [&mut self.full, &mut self.lazy] {
            h.advance(Duration::from_millis(600));
        }
    }

    fn wheel(&mut self, rng: &mut Rng) {
        let lines = rng.pick(&[-1.0, -1.0, 1.0, -0.4, -3.0, 3.0, -12.0, 12.0, -60.0, 60.0]);
        self.when = format!("{}: con lăn {lines}", self.when);
        let (offset, built) = (self.scroll().offset, self.built());
        let at = centre(self.full.rect_of(&scroll_id()).expect("có sv"));
        self.full.scroll_at(at, lines);
        self.lazy.scroll_at(at, lines);
        self.frame_bounds();
        let what = if self.scroll().offset == offset {
            "at an edge"
        } else if self.built() == built {
            "same rows"
        } else {
            "new rows"
        };
        self.saw("wheel", what);
    }

    fn thumb(&mut self, rng: &mut Rng) {
        let info = self.scroll();
        let Some(thumb) = info.thumb else {
            return;
        };
        let built = self.built();
        let from = centre(thumb);
        self.when = format!("{}: kéo con trượt", self.when);
        self.send(PlatformEvent::PointerMoved { position: from });
        self.send(button(ButtonState::Pressed, from));
        let mut to = from;
        for _ in 0..1 + rng.below(3) {
            let y = info.track.origin.y + rng.below(info.track.size.height as usize + 1) as f32;
            to = Point::new(from.x, y);
            self.send(PlatformEvent::PointerMoved { position: to });
        }
        self.send(button(ButtonState::Released, to));
        if self.built() != built {
            self.saw("thumb", "new rows");
        }
    }

    fn tab(&mut self, rng: &mut Rng) {
        let shift = rng.chance(40);
        let was = self.list_focused();
        self.when = format!("{}: Tab (lùi: {shift})", self.when);
        self.send(key_event(NamedKey::Tab, ButtonState::Pressed, false, shift));
        self.send(key_event(
            NamedKey::Tab,
            ButtonState::Released,
            false,
            shift,
        ));
        match (was, self.list_focused()) {
            (false, true) => self.saw("tab", "enters the list"),
            (true, false) => self.saw("tab", "leaves the list"),
            _ => {}
        }
    }

    fn data(&mut self, rng: &mut Rng) {
        let groups = self.full.app().groups.clone();
        let rows = rows_of(&groups).len();
        if rows == 0 {
            self.when = format!("{}: thêm lại dữ liệu", self.when);
            let keys: Vec<String> = (0..10 + rng.below(30)).map(|_| self.fresh_key()).collect();
            self.edit(|app| {
                app.groups[0].collapsed = false;
                app.groups[0].items.clone_from(&keys);
            });
            self.saw("data", "refill");
            return;
        }
        let active = active(&self.full);
        // (nhóm, vị trí) của hàng hoạt động, nếu là một mục.
        let at_active = active.as_ref().and_then(|key| {
            let spot =
                |(g, group): (usize, &Group)| Some((g, group.items.iter().position(|k| k == key)?));
            groups.iter().enumerate().find_map(spot)
        });
        let g = rng.below(groups.len());
        let len = groups[g].items.len();
        let choice = rng.below(16);
        self.when = format!("{}: dữ liệu {choice}", self.when);
        match choice {
            0..=3 => {
                let at = rng.below(len + 1);
                let keys: Vec<String> = (0..1 + rng.below(12)).map(|_| self.fresh_key()).collect();
                self.edit(|app| {
                    app.groups[g].items.splice(at..at, keys.iter().cloned());
                });
                self.saw("data", "insert");
            }
            4..=6 if len > 0 => {
                let from = rng.below(len);
                let to = (from + 1 + rng.below(6)).min(len);
                self.edit(|app| drop(app.groups[g].items.drain(from..to)));
                self.saw("data", "remove");
            }
            7 | 8 => {
                if let Some((g, i)) = at_active {
                    self.edit(|app| drop(app.groups[g].items.remove(i)));
                    self.saw("data", "remove the active row");
                }
            }
            9 | 10 => {
                if let Some((from, i)) = at_active {
                    let to = rng.below(groups.len());
                    let end = groups[to].items.len() - usize::from(to == from);
                    let at = rng.below(end + 1);
                    self.edit(|app| {
                        let key = app.groups[from].items.remove(i);
                        app.groups[to].items.insert(at, key);
                    });
                    self.saw("data", "move the active row");
                }
            }
            11 | 12 => {
                if groups[g].titled {
                    self.edit(|app| app.groups[g].collapsed ^= true);
                    self.saw("data", "toggle");
                }
            }
            13 | 14 => {
                let key =
                    (len > 0 && rng.chance(80)).then(|| groups[g].items[rng.below(len)].clone());
                self.edit(|app| app.selected.clone_from(&key));
                self.saw("data", "select");
            }
            15 => {
                self.edit(|app| {
                    for group in &mut app.groups {
                        group.titled = false;
                        group.items.clear();
                    }
                });
                self.saw("data", "empty");
            }
            _ => {}
        }
    }

    fn fresh_key(&mut self) -> String {
        self.next_key += 1;
        format!("k{}", self.next_key)
    }

    fn resize(&mut self, rng: &mut Rng) {
        let height = rng.pick(&[90.0, 150.0, 360.0, 500.0]);
        self.when = format!("{}: cửa sổ cao {height}", self.when);
        self.window = Size::new(300.0, height);
        let scale_factor = rng.pick(&[1.0, 1.25, 1.5]);
        self.send(PlatformEvent::Resized {
            size: self.window,
            scale_factor,
        });
        self.saw("window", "resize");
    }

    fn modal(&mut self, rng: &mut Rng) {
        if self.full.app().modal {
            self.when = format!("{}: đóng modal", self.when);
            self.send(key_event(
                NamedKey::Escape,
                ButtonState::Pressed,
                false,
                false,
            ));
            self.send(key_event(
                NamedKey::Escape,
                ButtonState::Released,
                false,
                false,
            ));
            assert!(!self.full.app().modal, "{}", self.when);
            self.saw("modal", "closes");
        } else if rng.chance(50) {
            self.when = format!("{}: mở modal", self.when);
            self.edit(|app| app.modal = true);
            self.saw("modal", "opens");
        }
    }

    fn step(&mut self, rng: &mut Rng) {
        if self.full.app().modal && rng.chance(60) {
            self.modal(rng);
            return;
        }
        match rng.below(100) {
            0..=44 if self.list_focused() => self.key(rng),
            0..=19 => self.tab(rng),
            20..=56 => self.click(rng),
            57..=69 => self.wheel(rng),
            70..=76 => self.thumb(rng),
            77..=80 => self.tab(rng),
            81..=93 => self.data(rng),
            94..=96 => self.resize(rng),
            _ => self.modal(rng),
        }
    }
}

/// Chạy một kịch bản; trả bộ đếm phủ.
fn run(seed: u64, ops: usize) -> Coverage {
    let mut rng = Rng::new(seed);
    let mut pair = Pair::new(seed, &mut rng);
    for step in 0..ops {
        pair.when = format!("hạt {seed}, bước {step}");
        pair.step(&mut rng);
        pair.compare();
    }
    pair.coverage
}

#[test]
fn random_reference_model_agrees_with_list_view() {
    // `run` so hai app sau mỗi thao tác; ở đây còn đòi các kịch bản đã đi qua mọi ô của `EXPECTED`.
    let mut total = Coverage::new();
    for seed in 1..=SEEDS {
        for (cell, n) in run(seed, OPS) {
            *total.entry(cell).or_default() += n;
        }
    }
    let missing: Vec<_> = EXPECTED
        .iter()
        .filter(|cell| !total.contains_key(*cell))
        .collect();
    assert!(
        missing.is_empty(),
        "kịch bản ngẫu nhiên không chạm các ô {missing:?}; đã chạm: {total:#?}"
    );
}

#[test]
fn the_random_scenarios_are_deterministic_and_cover_every_cell() {
    assert_eq!(run(7, OPS), run(7, OPS), "cùng hạt, cùng kịch bản");
    assert_ne!(run(7, OPS), run(8, OPS), "hạt khác, kịch bản khác");
    // Mọi ô sinh ra đều được kể trong `EXPECTED`: thêm nhánh mà quên đòi phủ thì lộ ở đây.
    for seed in 1..=20 {
        for cell in run(seed, OPS).keys() {
            assert!(EXPECTED.contains(cell), "{cell:?} không có trong EXPECTED");
        }
    }
}
