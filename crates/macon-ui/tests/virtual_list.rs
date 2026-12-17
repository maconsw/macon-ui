//! Test của U-VIRTUAL-LIST: `VirtualList` (danh sách chỉ dựng hàng quanh vùng nhìn). Phủ: dải hàng có node, hình học theo
//! chỉ số, bàn phím, chuột, con lăn, kéo con trượt, đổi dữ liệu, hợp đồng lỗi E1/E2/E3, miền đầu vào, golden. Thuần CPU:
//! `FakeHost`, đo giả 0,5 em mỗi ký tự. Mô hình ngẫu nhiên so với `ListView` ở `tests/virtual_list_model.rs`, phép đo ở
//! `tests/bench_virtual_list.rs`. Golden ở `tests/golden/virtual_list/`; ghi lại bằng `MACON_UI_UPDATE_GOLDEN=1`.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use macon_ui::app::{UiCx, UiError, UiFrameStats};
use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::display_list::{DisplayList, Primitive};
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, Key as InputKey, Modifiers, NamedKey, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::id::{Key, WidgetId};
use macon_ui::layouts::{LayoutNode, Length, ScrollInfo};
use macon_ui::runtime::{ReconcileError, Ui};
use macon_ui::styles::audit_text_contrast;
use macon_ui::testing::{
    Harness, assert_golden, audit_targets, audit_text_sizes, dump_display_list,
};
use macon_ui::themes::Theme;
use macon_ui::widgets::list::{ListHeader, ListItem};
use macon_ui::widgets::modal::Modal;
use macon_ui::widgets::virtual_list::{RowHeight, VirtualList, VirtualListError, VirtualRow};

const VIEWPORT: Size = Size {
    width: 400.0,
    height: 400.0,
};
const ROW: f32 = 28.0;
const VIEW_H: f32 = 280.0;

#[derive(Debug, Clone, PartialEq)]
enum Msg {
    Select(String),
    Activate(String),
    Toggle(String),
    Reveal,
    Before,
    After,
    Close,
}

/// Một hàng của dữ liệu: tiêu đề nhóm, hay mục (có thể thuộc nhóm có tiêu đề ở chỉ số `header`).
#[derive(Debug, Clone)]
enum Row {
    Header { key: String, collapsed: bool },
    Item { key: String, header: Option<usize> },
}

impl Row {
    fn key(&self) -> &str {
        match self {
            Self::Header { key, .. } | Self::Item { key, .. } => key,
        }
    }
}

/// Dữ liệu của danh sách: hàng thật, hoặc `n` hàng sinh từ chỉ số (khoá `r<i>`, không tốn bộ nhớ theo `n`).
#[derive(Clone)]
enum Data {
    Rows(Arc<Vec<Row>>),
    Synthetic(usize),
}

impl Data {
    /// `n` mục có thật trong bộ nhớ (để sửa).
    fn items(n: usize) -> Self {
        let rows = (0..n)
            .map(|i| Row::Item {
                key: format!("r{i}"),
                header: None,
            })
            .collect();
        Self::Rows(Arc::new(rows))
    }

    fn len(&self) -> usize {
        match self {
            Self::Rows(rows) => rows.len(),
            Self::Synthetic(n) => *n,
        }
    }

    fn key(&self, i: usize) -> String {
        match self {
            Self::Rows(rows) => rows[i].key().to_owned(),
            Self::Synthetic(n) => {
                assert!(i < *n, "chỉ số {i} ngoài {n} hàng");
                format!("r{i}")
            }
        }
    }

    /// Chỉ số của hàng đầu tiên có khoá `key`.
    fn position(&self, key: &str) -> Option<usize> {
        match self {
            Self::Rows(rows) => rows.iter().position(|r| r.key() == key),
            Self::Synthetic(n) => key.strip_prefix('r')?.parse().ok().filter(|i| i < n),
        }
    }
}

/// Lời gọi closure của danh sách chính.
#[derive(Default)]
struct Calls {
    row: Vec<usize>,
    key_of: Vec<usize>,
}

/// Cách app cấp `index_of`.
#[derive(Clone, Copy, PartialEq)]
enum IndexOf {
    None,
    Good,
    /// Trả chỉ số ngoài danh sách.
    OutOfRange,
    /// Trả chỉ số của hàng khác.
    Wrong,
}

#[derive(Clone, Copy, PartialEq)]
enum Shape {
    /// `ScrollView` cao 280 chứa danh sách.
    Scroll,
    /// `ScrollView` cao bằng cửa sổ.
    Fill,
    /// Không có `ScrollView`.
    Bare,
    /// Một `ScrollView` trong một `ScrollView`.
    Nested,
    /// Hai danh sách ảo trong một `ScrollView`.
    Two,
}

struct App {
    data: Data,
    selected: Option<String>,
    log: Vec<Msg>,
    height: RowHeight,
    overscan: Option<usize>,
    index_of: IndexOf,
    /// Đè `first_selected` (mặc định: vị trí của `selected`).
    first: Option<Option<usize>>,
    /// `key_of` trả khoá sai ở chỉ số này.
    lie_at: Option<usize>,
    shape: Shape,
    dark: bool,
    disabled: bool,
    buttons: bool,
    modal: bool,
    /// Khoảng trống phía trên danh sách, trong cùng `ScrollView` (dp).
    lead: f32,
    /// Đích của `Msg::Reveal`.
    reveal: Option<WidgetId>,
    /// Đè `controls.min_target` của theme.
    min_target: Option<f32>,
    calls: Arc<Mutex<Calls>>,
}

impl App {
    fn new(data: Data) -> Self {
        Self {
            data,
            selected: None,
            log: Vec::new(),
            height: RowHeight::Fixed(ROW),
            overscan: None,
            index_of: IndexOf::None,
            first: None,
            lie_at: None,
            shape: Shape::Scroll,
            dark: false,
            disabled: false,
            buttons: false,
            modal: false,
            lead: 0.0,
            reveal: None,
            min_target: None,
            calls: Arc::default(),
        }
    }

    fn flat(n: usize) -> Self {
        Self::new(Data::Synthetic(n))
    }

    fn rows(n: usize) -> Self {
        Self::new(Data::items(n))
    }

    /// Sửa các hàng.
    fn edit(&mut self, f: impl FnOnce(&mut Vec<Row>)) {
        let Data::Rows(rows) = &mut self.data else {
            panic!("dữ liệu sinh từ chỉ số không sửa được");
        };
        f(Arc::make_mut(rows));
    }

    fn description(&self) -> VirtualList<Msg> {
        let (keys, rows) = (self.data.clone(), self.data.clone());
        let (key_calls, row_calls) = (Arc::clone(&self.calls), Arc::clone(&self.calls));
        let lie_at = self.lie_at;
        let selected = self.selected.clone();
        let mut list = VirtualList::new(
            self.data.len(),
            self.height,
            move |i| {
                key_calls.lock().unwrap().key_of.push(i);
                if lie_at == Some(i) {
                    Key::new("sai")
                } else {
                    Key::new(keys.key(i))
                }
            },
            move |i| {
                row_calls.lock().unwrap().row.push(i);
                build_row(&rows, i, selected.as_deref())
            },
        );
        if let Some(rows) = self.overscan {
            list = list.overscan(rows);
        }
        let first = self.first.unwrap_or_else(|| {
            let key = self.selected.as_deref()?;
            self.data.position(key)
        });
        list = list.first_selected(first);
        let data = self.data.clone();
        match self.index_of {
            IndexOf::None => list,
            IndexOf::Good => list.index_of(move |key| data.position(key.as_str())),
            IndexOf::OutOfRange => list.index_of(|_| Some(usize::MAX)),
            IndexOf::Wrong => list.index_of(|_| Some(0)),
        }
    }
}

fn build_row(data: &Data, i: usize, selected: Option<&str>) -> VirtualRow<Msg> {
    let item = |key: &str, header| VirtualRow::Item {
        item: ListItem::new(key, format!("Mục {key}"), Msg::Select(key.to_owned()))
            .selected(selected == Some(key))
            .on_activate(Msg::Activate(key.to_owned())),
        header,
    };
    match data {
        Data::Synthetic(_) => item(&data.key(i), None),
        Data::Rows(rows) => match &rows[i] {
            Row::Item { key, header } => item(key, *header),
            Row::Header { key, collapsed } => VirtualRow::Header(
                ListHeader::new(key.as_str(), format!("Nhóm {key}"))
                    .collapsed(*collapsed)
                    .on_toggle(Msg::Toggle(key.clone())),
            ),
        },
    }
}

impl Ui for App {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        if let Msg::Select(key) = &msg {
            self.selected = Some(key.clone());
        }
        self.log.push(msg);
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        if msg == Msg::Reveal {
            let id = self.reveal.clone().expect("có đích để cuộn tới");
            cx.scroll_into_view(&id);
            return;
        }
        self.update(msg);
    }

    fn theme(&self) -> Theme {
        let mut theme = if self.dark {
            Theme::dark()
        } else {
            Theme::light()
        };
        if let Some(target) = self.min_target {
            theme.controls.min_target = target;
        }
        theme
    }

    fn view(&self) -> Element<Msg> {
        let list = Element::virtual_list(self.description())
            .with_key("list")
            .disabled(self.disabled);
        let scroll = |children: Vec<Element<Msg>>| {
            let mut kids = Vec::new();
            if self.lead > 0.0 {
                kids.push(Element::label("đầu").height(Length::Fixed(self.lead)));
            }
            kids.extend(children);
            Element::scroll_view(kids)
                .with_key("sv")
                .width(Length::Fixed(240.0))
                .surface(SurfaceRole::Surface)
        };
        let body = match self.shape {
            Shape::Scroll => scroll(vec![list]).height(Length::Fixed(VIEW_H)),
            Shape::Fill => scroll(vec![list]).height(Length::Fill(1.0)),
            Shape::Bare => list.width(Length::Fixed(240.0)),
            Shape::Two => {
                let other = Element::virtual_list(App::flat(500).description()).with_key("other");
                scroll(vec![list, other]).height(Length::Fixed(VIEW_H))
            }
            Shape::Nested => scroll(vec![
                Element::label("trên").height(Length::Fixed(100.0)),
                Element::scroll_view(vec![list])
                    .with_key("inner")
                    .width(Length::Fill(1.0))
                    .height(Length::Fixed(400.0)),
                Element::label("dưới").height(Length::Fixed(100.0)),
            ])
            .height(Length::Fixed(VIEW_H)),
        };
        let mut column = Vec::new();
        if self.buttons {
            column.push(Element::button("Trước", Msg::Before).with_key("before"));
        }
        column.push(body);
        if self.buttons {
            column.push(Element::button("Sau", Msg::After).with_key("after"));
        }
        let base = Element::column(column)
            .with_key("main")
            .height(Length::Fill(1.0));
        if self.modal {
            let dialog = Modal::new(
                Element::column(vec![Element::button("Ok", Msg::Close).with_key("ok")])
                    .with_key("body"),
            )
            .on_dismiss(Msg::Close);
            Element::stack(vec![base, Element::modal(dialog).with_key("dialog")])
        } else {
            Element::stack(vec![base])
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Tiện ích
// ---------------------------------------------------------------------------------------------

fn harness(app: App) -> Harness<App> {
    Harness::new(app, VIEWPORT)
}

fn list_node(h: &Harness<App>) -> &LayoutNode {
    h.layout()
        .nodes()
        .iter()
        .find(|node| node.tag == "virtual_list")
        .expect("có danh sách ảo trong layout")
}

fn list_id(h: &Harness<App>) -> WidgetId {
    list_node(h).id.clone()
}

fn row_id(h: &Harness<App>, key: &str) -> WidgetId {
    list_id(h).keyed_child(Key::new(key))
}

fn row_rect(h: &Harness<App>, key: &str) -> Rect {
    h.rect_of(&row_id(h, key))
        .unwrap_or_else(|| panic!("hàng {key} không có node"))
}

fn sv_id() -> WidgetId {
    WidgetId::from_keys(["main", "sv"])
}

fn scroll_info(h: &Harness<App>) -> ScrollInfo {
    h.layout()
        .get(&sv_id())
        .and_then(|node| node.scroll)
        .expect("sv cuộn được")
}

fn offset(h: &Harness<App>) -> f32 {
    scroll_info(h).offset
}

/// Độ lệch mà runtime giữ (có thể khác layout khi khung lỗi).
fn stored_offset(h: &Harness<App>) -> f32 {
    h.ui_app()
        .runtime()
        .scroll_offset(&sv_id())
        .expect("sv có state")
}

fn active(h: &Harness<App>) -> Option<String> {
    h.ui_app()
        .runtime()
        .state(&list_id(h))
        .and_then(|state| state.active_item.as_ref())
        .map(|key| key.as_str().to_owned())
}

fn stats(h: &Harness<App>) -> UiFrameStats {
    h.ui_app().frame_stats()
}

fn last_error(h: &Harness<App>) -> Option<UiError> {
    h.ui_app().last_error().cloned()
}

/// Khoá của các hàng có node của danh sách đầu tiên, theo thứ tự.
fn built_keys(h: &Harness<App>) -> Vec<String> {
    let nodes = h.layout().nodes();
    let list = nodes
        .iter()
        .position(|node| node.tag == "virtual_list")
        .expect("có danh sách ảo");
    nodes
        .iter()
        .filter(|node| node.parent == Some(list))
        .map(|node| match node.id.path().last() {
            Some(macon_ui::id::Segment::Keyed(key)) => key.as_str().to_owned(),
            other => panic!("id hàng lạ {other:?}"),
        })
        .collect()
}

/// Dải chỉ số của các hàng có node (kiểm luôn rằng chúng liền nhau).
fn window(h: &Harness<App>) -> Range<usize> {
    let keys = built_keys(h);
    let data = &h.app().data;
    let Some(first) = keys.first() else {
        return 0..0;
    };
    let start = data.position(first).expect("khoá của một hàng");
    for (k, key) in keys.iter().enumerate() {
        assert_eq!(*key, data.key(start + k), "hàng có node phải liền nhau");
    }
    start..start + keys.len()
}

fn take_calls(h: &Harness<App>) -> Calls {
    std::mem::take(&mut *h.app().calls.lock().unwrap())
}

fn bottom(r: Rect) -> f32 {
    r.origin.y + r.size.height
}

/// Bất biến sau một khung dựng thành công, cho mọi danh sách ảo của cây: I1 (hàng giao vùng nhìn đều có node), I2 (số hàng có
/// node bị chặn), I3 (hàng `i` nằm ở `i × h`, cao `h`), nhiều nhất hai lần áp và hai lượt layout.
fn check(h: &Harness<App>, row_height: f32, overscan: usize, when: &str) {
    assert_eq!(last_error(h), None, "{when}: lỗi khung");
    let nodes = h.layout().nodes();
    let frame = nodes[0].rect;
    for (at, list) in nodes.iter().enumerate() {
        if list.tag != "virtual_list" {
            continue;
        }
        let total = (list.content.size.height / row_height).round() as usize;
        let clip = list.clip.unwrap_or(frame);
        let view_top = clip.origin.y.max(frame.origin.y);
        let view_end = bottom(clip).min(bottom(frame));
        let view_h = (view_end - view_top).max(0.0);
        let rows: Vec<&LayoutNode> = nodes.iter().filter(|n| n.parent == Some(at)).collect();
        let first = rows.first().map_or(0, |row| {
            ((row.rect.origin.y - list.content.origin.y) / row_height).round() as usize
        });
        for (k, row) in rows.iter().enumerate() {
            assert_eq!(row.tag, "list_entry", "{when}");
            let want =
                f64::from(list.content.origin.y) + (first + k) as f64 * f64::from(row_height);
            let gap = (f64::from(row.rect.origin.y) - want).abs();
            assert!(gap <= 0.51, "{when}: hàng {} ở {:?}", first + k, row.rect);
            assert!(
                (row.rect.size.height - row_height).abs() <= 1.01,
                "{when}: hàng {} cao {}",
                first + k,
                row.rect.size.height
            );
        }
        // Dải được dựng theo vùng nhìn lúc đó, không cao hơn cửa sổ.
        let bound = (frame.size.height / row_height).ceil() as usize + 3 + 2 * overscan;
        assert!(rows.len() <= bound, "{when}: {} hàng > {bound}", rows.len());
        if view_h > 0.0 {
            let top = (view_top - list.content.origin.y) / row_height;
            let end = (view_end - list.content.origin.y) / row_height;
            let from = (top + 1.0e-3).floor().max(0.0) as usize;
            let to = ((end - 1.0e-3).ceil().max(0.0) as usize).min(total);
            for i in from..to {
                assert!(
                    (first..first + rows.len()).contains(&i),
                    "{when}: hàng {i} thấy được mà không có node (có {first}..{})",
                    first + rows.len()
                );
            }
        }
    }
    let stats = stats(h);
    assert!(stats.applies <= 2, "{when}: {} lần áp", stats.applies);
    assert!(
        stats.layout_passes <= 2,
        "{when}: {} layout",
        stats.layout_passes
    );
}

fn ok(h: &Harness<App>, when: &str) {
    check(h, ROW, 4, when);
}

fn focus_list(h: &mut Harness<App>) {
    if h.app().buttons {
        h.press("Tab");
    }
    h.press("Tab");
    assert_eq!(h.focused(), Some(list_id(h)), "Tab phải vào danh sách");
}

fn key_event(key: NamedKey, state: ButtonState) -> PlatformEvent {
    PlatformEvent::key(InputKey::Named(key), state, false, Modifiers::default())
}

/// Nhấn `key` (một khung), trả bộ đếm của khung đó, rồi nhả.
fn press(h: &mut Harness<App>, key: NamedKey) -> UiFrameStats {
    h.send(key_event(key, ButtonState::Pressed));
    let stats = stats(h);
    h.send(key_event(key, ButtonState::Released));
    stats
}

fn button(p: Point, state: ButtonState) -> PlatformEvent {
    PlatformEvent::PointerButton {
        button: PointerButton::Primary,
        state,
        position: p,
    }
}

fn centre(r: Rect) -> Point {
    Point::new(
        r.origin.x + r.size.width / 2.0,
        r.origin.y + r.size.height / 2.0,
    )
}

fn wheel(h: &mut Harness<App>, lines: f32) {
    h.scroll_at(Point::new(100.0, 60.0), lines);
}

/// Kéo con trượt của `sv` tới chỗ ứng với độ lệch `to`; trả bộ đếm của khung kéo.
fn drag_thumb(h: &mut Harness<App>, to: f32) -> UiFrameStats {
    let info = scroll_info(h);
    let thumb = info.thumb.expect("có con trượt");
    let from = centre(thumb);
    let free = info.track.size.height - thumb.size.height;
    let dy = free * (to - info.offset) / info.max_offset;
    let end = Point::new(from.x, from.y + dy);
    h.send(button(from, ButtonState::Pressed));
    h.hover(end);
    let stats = stats(h);
    h.send(button(end, ButtonState::Released));
    stats
}

fn flat(list: &DisplayList) -> Vec<Primitive> {
    fn walk(list: &DisplayList, out: &mut Vec<Primitive>) {
        for p in list.iter() {
            match p {
                Primitive::Clip(group) => walk(group.content(), out),
                other => out.push(other.clone()),
            }
        }
    }
    let mut out = Vec::new();
    walk(list, &mut out);
    out
}

/// Các vòng focus đã vẽ.
fn rings(h: &mut Harness<App>) -> Vec<Rect> {
    let color = h.app().theme().colors.focus_ring;
    flat(h.render())
        .iter()
        .filter_map(|p| match p {
            Primitive::Rect(r) if r.border.as_ref().is_some_and(|b| b.color == color) => {
                Some(r.rect)
            }
            _ => None,
        })
        .collect()
}

/// Khung kế (không đổi gì) coi mọi nút như chưa vẽ: khung vừa rồi vẽ trên layout cũ.
fn layout_was_stale(h: &mut Harness<App>) -> bool {
    h.render();
    let nodes = h.layout().nodes().len() as u64;
    let bits = stats(h).bit_counts;
    assert!(
        bits.structure == 0 || bits.structure == nodes,
        "bit của khung không đổi gì phải là không hay tất cả: {bits:?}"
    );
    bits.structure == nodes
}

fn duplicate(error: &Option<UiError>) -> Option<&str> {
    match error {
        Some(UiError::Reconcile(ReconcileError::DuplicateKey { key, .. })) => Some(key.as_str()),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// Dải hàng có node và hình học
// ---------------------------------------------------------------------------------------------

#[test]
fn fixed_rows_materialize_only_the_window_plus_overscan() {
    let mut h = harness(App::flat(10_000));
    ok(&h, "khung đầu");
    // Khung đầu chưa có layout: dự đoán theo chiều cao cửa sổ (15 hàng), cộng 4 hàng dựng thêm.
    assert_eq!(window(&h), 0..19);
    h.app_mut();
    h.render();
    ok(&h, "dựng lại");
    // 10 hàng thấy được, một hàng biên (phép snap), 4 hàng dựng thêm.
    assert_eq!(window(&h), 0..15);
    wheel(&mut h, -100.0);
    let first = (offset(&h) / ROW).floor() as usize;
    let rows = window(&h);
    assert!(
        first - rows.start <= 5 && rows.end - first <= 10 + 6,
        "{rows:?}"
    );
}

#[test]
fn node_count_is_bounded_for_300_10k_and_100k_rows() {
    let counts: Vec<usize> = [300, 10_000, 100_000]
        .into_iter()
        .map(|n| {
            let mut h = harness(App::flat(n));
            ok(&h, "khung đầu");
            let first = h.layout().nodes().len();
            wheel(&mut h, -20.0);
            ok(&h, "cuộn");
            first.max(h.layout().nodes().len())
        })
        .collect();
    assert_eq!(counts[0], counts[1]);
    assert_eq!(counts[1], counts[2]);
    assert!((15..35).contains(&counts[0]), "{counts:?}");
}

#[test]
fn the_list_is_as_tall_as_total_times_row_height() {
    let h = harness(App::flat(10_000));
    ok(&h, "khung đầu");
    assert_eq!(list_node(&h).rect.size.height, 280_000.0);
    assert_eq!(scroll_info(&h).max_offset, 280_000.0 - VIEW_H);
}

#[test]
fn rows_sit_at_index_times_height_after_any_scroll() {
    let mut h = harness(App::flat(1_000));
    for lines in [-1.0, -7.0, -30.0, 12.0, -100.0, 60.0, 500.0, -5_000.0] {
        wheel(&mut h, lines);
        ok(&h, &format!("con lăn {lines}"));
        let rows = window(&h);
        let first = row_rect(&h, &format!("r{}", rows.start));
        assert_eq!(first.origin.y, rows.start as f32 * ROW - offset(&h));
    }
    assert_eq!(window(&h).end, 1_000);
}

#[test]
fn a_first_frame_in_a_tall_window_is_covered() {
    let mut app = App::flat(10_000);
    app.shape = Shape::Fill;
    let h = Harness::new(app, Size::new(400.0, 2_000.0));
    ok(&h, "cửa sổ cao 2000");
    assert!(window(&h).end >= 72, "{:?}", window(&h));
    assert_eq!(
        stats(&h).applies,
        1,
        "chưa có layout thì dự đoán theo cửa sổ"
    );
}

#[test]
fn resizing_taller_covers_the_new_viewport() {
    let mut app = App::flat(10_000);
    app.shape = Shape::Fill;
    let mut h = Harness::new(app, Size::new(400.0, 200.0));
    ok(&h, "cửa sổ cao 200");
    h.send(PlatformEvent::Resized {
        size: Size::new(400.0, 1_500.0),
        scale_factor: 1.0,
    });
    ok(&h, "cửa sổ cao 1500");
    assert!(window(&h).end >= 54, "{:?}", window(&h));
    assert_eq!(offset(&h), 0.0);
    let frame = stats(&h);
    assert_eq!((frame.applies, frame.layout_passes), (2, 2));
}

#[test]
fn two_virtual_lists_in_one_scroll_view_are_both_covered() {
    let mut app = App::flat(20);
    app.shape = Shape::Two;
    let mut h = harness(app);
    ok(&h, "khung đầu");
    for _ in 0..12 {
        wheel(&mut h, -3.0);
        ok(&h, "cuộn");
    }
    assert!(offset(&h) > 560.0, "đã qua danh sách đầu");
    h.click_at(Point::new(100.0, 60.0));
    let other = WidgetId::from_keys(["main", "sv", "other"]);
    assert_eq!(h.focused(), Some(other));
    press(&mut h, NamedKey::End);
    ok(&h, "cuối danh sách thứ hai");
    assert_eq!(offset(&h), scroll_info(&h).max_offset);
}

#[test]
fn a_virtual_list_outside_any_scroll_view_covers_the_window() {
    let mut app = App::flat(10_000);
    app.shape = Shape::Bare;
    let h = harness(app);
    ok(&h, "khung đầu");
    assert!(window(&h).end >= 15, "{:?}", window(&h));
}

#[test]
fn nested_scroll_views_are_covered() {
    let mut app = App::flat(1_000);
    app.shape = Shape::Nested;
    let mut h = harness(app);
    ok(&h, "khung đầu");
    let inner = Point::new(100.0, 200.0);
    for lines in [-5.0, -40.0, -3.0] {
        h.scroll_at(inner, lines);
        ok(&h, "cuộn trong");
    }
    assert_eq!(offset(&h), 0.0, "chỉ `ScrollView` trong cuộn");
    assert!(window(&h).start > 0);
    // Trên nhãn phía trên: cuộn `ScrollView` ngoài.
    h.scroll_at(Point::new(100.0, 20.0), -2.0);
    assert!(offset(&h) > 0.0);
    ok(&h, "cuộn ngoài");
    focus_list(&mut h);
    press(&mut h, NamedKey::End);
    ok(&h, "End cuộn cả hai");
    let last = row_rect(&h, "r999");
    assert!(last.origin.y >= 0.0 && bottom(last) <= VIEW_H, "{last:?}");
}

#[test]
fn a_list_below_other_content_is_covered_after_the_content_changes() {
    let mut app = App::flat(1_000);
    app.lead = 5_000.0;
    let mut h = harness(app);
    ok(&h, "danh sách ngoài khung");
    h.app_mut().lead = 10.0;
    h.render();
    ok(&h, "nội dung phía trên co lại");
    assert!(window(&h).end >= 10);
    h.app_mut().lead = 5_000.0;
    h.render();
    ok(&h, "nội dung phía trên dài ra");
    h.render();
    h.app_mut().lead = 5_001.0;
    h.render();
    assert_eq!(window(&h), 0..0, "không hàng nào thấy được");
}

// ---------------------------------------------------------------------------------------------
// Bàn phím
// ---------------------------------------------------------------------------------------------

#[test]
fn keyboard_reaches_row_9000_of_10000_with_the_list_view_offset() {
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    for i in 1..=9_000 {
        press(&mut h, NamedKey::ArrowDown);
        if i % 500 == 0 {
            ok(&h, &format!("lần ↓ thứ {i}"));
        }
    }
    assert_eq!(active(&h).as_deref(), Some("r9000"));
    assert_eq!(offset(&h), 9_001.0 * ROW - VIEW_H);
    let row = row_rect(&h, "r9000");
    assert_eq!(bottom(row), VIEW_H);
    assert_eq!(rings(&mut h), [row]);
}

#[test]
fn home_and_end_jump_to_the_first_and_last_row() {
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    press(&mut h, NamedKey::End);
    ok(&h, "End");
    assert_eq!(active(&h).as_deref(), Some("r9999"));
    assert_eq!(offset(&h), scroll_info(&h).max_offset);
    press(&mut h, NamedKey::ArrowDown);
    assert_eq!(active(&h).as_deref(), Some("r9999"), "↓ ở hàng cuối");
    press(&mut h, NamedKey::Home);
    ok(&h, "Home");
    assert_eq!(active(&h).as_deref(), Some("r0"));
    assert_eq!(offset(&h), 0.0);
    press(&mut h, NamedKey::ArrowUp);
    assert_eq!(active(&h).as_deref(), Some("r0"), "↑ ở hàng đầu");
}

#[test]
fn end_from_the_top_covers_the_last_rows_with_one_correction() {
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    let frame = press(&mut h, NamedKey::End);
    assert_eq!((frame.applies, frame.layout_passes), (2, 2));
    assert_eq!(frame.view_calls, 1);
    ok(&h, "End");
    assert_eq!(window(&h).end, 10_000);
    assert_eq!(offset(&h), scroll_info(&h).max_offset);
}

#[test]
fn end_then_up_stops_each_row_exactly_at_the_edge() {
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    press(&mut h, NamedKey::End);
    let end = offset(&h);
    for _ in 0..9 {
        press(&mut h, NamedKey::ArrowUp);
        assert_eq!(offset(&h), end, "hàng còn trong khung: không cuộn");
    }
    for i in (9_970..9_990).rev() {
        press(&mut h, NamedKey::ArrowUp);
        ok(&h, "↑");
        assert_eq!(active(&h), Some(format!("r{i}")));
        assert_eq!(offset(&h), i as f32 * ROW);
    }
}

#[test]
fn a_down_press_needs_no_correction_pass() {
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    for i in 1..60 {
        let frame = press(&mut h, NamedKey::ArrowDown);
        assert_eq!(frame.applies, 1, "lần ↓ thứ {i}");
        ok(&h, "↓");
    }
    assert_eq!(offset(&h), 60.0 * ROW - VIEW_H);
}

#[test]
fn an_offscreen_active_row_survives_and_down_reveals_it() {
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    press(&mut h, NamedKey::ArrowDown);
    wheel(&mut h, -300.0);
    ok(&h, "cuộn xa");
    assert!(!window(&h).contains(&1), "hàng 1 không còn node");
    assert_eq!(active(&h).as_deref(), Some("r1"));
    assert_eq!(rings(&mut h), [], "vòng nằm ngoài khung");
    press(&mut h, NamedKey::ArrowDown);
    ok(&h, "↓");
    assert_eq!(active(&h).as_deref(), Some("r2"));
    assert_eq!(offset(&h), 2.0 * ROW, "hàng 2 ở mép trên");
    let row = row_rect(&h, "r2");
    assert_eq!(rings(&mut h), [row]);
}

#[test]
fn enter_and_space_on_an_offscreen_active_row_send_its_messages() {
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    press(&mut h, NamedKey::ArrowDown);
    wheel(&mut h, -300.0);
    press(&mut h, NamedKey::Enter);
    assert_eq!(h.app().log, [Msg::Activate("r1".into())]);
    wheel(&mut h, -300.0);
    press(&mut h, NamedKey::Space);
    assert_eq!(
        h.app().log,
        [Msg::Activate("r1".into()), Msg::Select("r1".into())]
    );
    ok(&h, "sau Space");
}

/// Các nhóm có tiêu đề, mỗi nhóm `(số mục, đang thu)`; mục của nhóm đang thu không có trong dữ liệu.
fn groups(spec: &[(usize, bool)]) -> App {
    let mut rows = Vec::new();
    for (g, &(items, collapsed)) in spec.iter().enumerate() {
        let header = rows.len();
        rows.push(Row::Header {
            key: format!("g{g}"),
            collapsed,
        });
        if !collapsed {
            rows.extend((0..items).map(|i| Row::Item {
                key: format!("g{g}-{i}"),
                header: Some(header),
            }));
        }
    }
    App::new(Data::Rows(Arc::new(rows)))
}

#[test]
fn left_on_an_item_jumps_to_its_header_and_toggles_it() {
    let mut h = harness(groups(&[(200, false), (200, false), (200, true)]));
    focus_list(&mut h);
    press(&mut h, NamedKey::End);
    assert_eq!(active(&h).as_deref(), Some("g2"));
    press(&mut h, NamedKey::ArrowLeft);
    assert_eq!(h.app().log, [], "nhóm đang thu: ← không làm gì");
    press(&mut h, NamedKey::ArrowRight);
    press(&mut h, NamedKey::Enter);
    assert_eq!(h.app().log, vec![Msg::Toggle("g2".into()); 2]);
    h.app_mut().log.clear();
    press(&mut h, NamedKey::ArrowUp);
    assert_eq!(active(&h).as_deref(), Some("g1-199"));
    take_calls(&h);
    press(&mut h, NamedKey::ArrowLeft);
    ok(&h, "←");
    assert_eq!(active(&h).as_deref(), Some("g1"), "nhảy lên tiêu đề");
    assert_eq!(h.app().log, [Msg::Toggle("g1".into())]);
    let calls = take_calls(&h);
    assert_eq!(calls.row[..2], [401, 201], "mục, rồi tiêu đề của nó");
}

#[test]
fn tab_is_one_stop_and_shift_tab_leaves() {
    let mut app = App::flat(10_000);
    app.buttons = true;
    let mut h = harness(app);
    focus_list(&mut h);
    ok(&h, "danh sách có focus");
    h.press("Tab");
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["main", "after"])));
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(list_id(&h)));
    h.press("Shift+Tab");
    assert_eq!(h.focused(), Some(WidgetId::from_keys(["main", "before"])));
}

#[test]
fn page_keys_are_swallowed_like_in_a_list_view() {
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    for key in [NamedKey::PageDown, NamedKey::PageUp] {
        press(&mut h, key);
        assert_eq!(offset(&h), 0.0);
        assert_eq!(active(&h).as_deref(), Some("r0"));
    }
}

#[test]
fn the_ring_box_from_the_table_equals_the_row_rect() {
    // Cao lẻ và tỉ lệ lẻ: hộp tính từ chỉ số phải trùng hộp đã snap của hàng.
    for (height, scale) in [(28.0, 1.0), (25.3, 1.25), (33.7, 1.5), (24.0, 2.0)] {
        let mut app = App::flat(10_000);
        app.height = RowHeight::Fixed(height);
        let mut h = Harness::builder(app, VIEWPORT).scale(scale).start();
        focus_list(&mut h);
        for key in [NamedKey::ArrowDown, NamedKey::End, NamedKey::ArrowUp] {
            for _ in 0..13 {
                press(&mut h, key);
            }
            check(&h, height, 4, "phím");
            let row = row_rect(&h, &active(&h).unwrap());
            assert_eq!(rings(&mut h), [row], "cao {height}, tỉ lệ {scale}, {key:?}");
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Con lăn, con trượt, cuộn vào tầm nhìn
// ---------------------------------------------------------------------------------------------

#[test]
fn wheel_scroll_rematerializes_without_calling_view() {
    let mut h = harness(App::flat(10_000));
    let views = h.view_count();
    take_calls(&h);
    let mut applied = 0;
    for _ in 0..40 {
        let before = window(&h);
        wheel(&mut h, -1.0);
        ok(&h, "con lăn");
        let frame = stats(&h);
        assert_eq!(frame.layout_passes, 1);
        assert_eq!(frame.applies, u64::from(window(&h) != before));
        applied += frame.applies;
        let rows = take_calls(&h).row;
        if frame.applies == 0 {
            assert_eq!(rows, [] as [usize; 0], "giữ dải cũ: không dựng hàng");
        } else {
            assert_eq!(rows, window(&h).collect::<Vec<_>>());
        }
    }
    assert_eq!(h.view_count(), views, "cuộn không gọi view");
    assert!(
        (3..20).contains(&applied),
        "dải phải đổi vài lần: {applied}"
    );
}

#[test]
fn a_wheel_notch_inside_the_overscan_keeps_the_rows() {
    let mut h = harness(App::flat(10_000));
    let before = window(&h);
    h.scroll_at(Point::new(100.0, 60.0), -0.25);
    assert!(offset(&h) > 0.0 && offset(&h) < 2.0 * ROW);
    ok(&h, "cuộn ít");
    assert_eq!(window(&h), before);
    assert_eq!((stats(&h).applies, stats(&h).layout_passes), (0, 1));
}

#[test]
fn dragging_the_thumb_to_row_9000_covers_it_in_the_same_frame() {
    let mut h = harness(App::flat(10_000));
    let views = h.view_count();
    let to = 9_000.0 * ROW;
    drag_thumb(&mut h, to);
    ok(&h, "kéo");
    // Một pixel của con trượt là khoảng 1.093 dp nội dung.
    assert!((offset(&h) - to).abs() < 1_100.0, "{}", offset(&h));
    assert!(window(&h).start > 8_900);
    assert_eq!(h.view_count(), views);
}

#[test]
fn dragging_the_thumb_far_beyond_m_needs_no_correction() {
    let mut h = harness(App::flat(10_000));
    let frame = drag_thumb(&mut h, 252_000.0);
    assert_eq!((frame.applies, frame.layout_passes), (1, 1));
    ok(&h, "kéo");
}

#[test]
fn scroll_into_view_far_away_in_a_relayout_frame() {
    // `scroll_into_view` của app tới danh sách đang focus đưa hàng hoạt động (không có node) vào khung.
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    press(&mut h, NamedKey::End);
    wheel(&mut h, 20_000.0);
    assert_eq!(offset(&h), 0.0);
    ok(&h, "về đầu");
    let list = list_id(&h);
    h.app_mut().reveal = Some(list);
    h.post([Msg::Reveal]);
    ok(&h, "cuộn vào tầm nhìn");
    let frame = stats(&h);
    assert_eq!((frame.applies, frame.layout_passes), (2, 2));
    assert_eq!(offset(&h), scroll_info(&h).max_offset);
}

// ---------------------------------------------------------------------------------------------
// Chuột
// ---------------------------------------------------------------------------------------------

#[test]
fn click_selects_and_double_click_activates() {
    let mut h = harness(App::flat(10_000));
    wheel(&mut h, -100.0);
    let key = format!("r{}", window(&h).start + 6);
    let id = row_id(&h, &key);
    h.click(&id);
    assert_eq!(h.app().log, [Msg::Select(key.clone())]);
    assert_eq!(active(&h), Some(key.clone()));
    assert_eq!(h.focused(), Some(list_id(&h)));
    h.advance(Duration::from_millis(50));
    h.click(&id);
    assert_eq!(h.app().log, [Msg::Select(key.clone()), Msg::Activate(key)]);
    ok(&h, "nhấp đúp");
}

#[test]
fn a_click_does_not_scroll() {
    let mut h = harness(App::flat(10_000));
    wheel(&mut h, -5.3);
    let before = offset(&h);
    // Hàng trên cùng bị cắt một phần.
    let first = (before / ROW).floor() as usize;
    assert!(first > 0 && before > first as f32 * ROW);
    h.click(&row_id(&h, &format!("r{first}")));
    assert_eq!(offset(&h), before);
    assert_eq!(active(&h), Some(format!("r{first}")));
    press(&mut h, NamedKey::ArrowDown);
    assert_eq!(active(&h), Some(format!("r{}", first + 1)), "↓ từ hàng đó");
    assert_eq!(stats(&h).virtual_key_scans, 0, "chỉ số ghi lúc nhấn đúng");
}

#[test]
fn a_row_leaving_the_window_while_pressed_cancels_the_click() {
    let mut h = harness(App::flat(10_000));
    let at = centre(row_rect(&h, "r3"));
    h.hover(at);
    h.send(button(at, ButtonState::Pressed));
    h.scroll_at(at, -200.0);
    assert!(window(&h).start > 3);
    h.scroll_at(at, 500.0);
    ok(&h, "về đầu");
    h.send(button(at, ButtonState::Released));
    assert_eq!(h.app().log, [], "hàng đã rời khung: không phải cú nhấp");
    h.click_at(at);
    assert_eq!(h.app().log, [Msg::Select("r3".into())]);
}

/// D2: giới hạn đã biết (ghi ở tài liệu widget). `ListView` giữ chuỗi nhấp ở ca này.
#[test]
fn a_completed_click_chain_is_lost_when_its_row_leaves_and_returns() {
    let mut h = harness(App::flat(10_000));
    let at = centre(row_rect(&h, "r3"));
    h.click_at(at);
    h.scroll_at(at, -200.0);
    assert!(window(&h).start > 3);
    h.scroll_at(at, 500.0);
    h.advance(Duration::from_millis(50));
    h.click_at(at);
    assert_eq!(
        h.app().log,
        [Msg::Select("r3".into()), Msg::Select("r3".into())],
        "lần nhấp thứ hai là lần đầu của chuỗi mới"
    );
}

#[test]
fn a_modal_blocks_keys_clicks_and_focus_of_the_list_below_it() {
    let mut h = harness(App::flat(10_000));
    focus_list(&mut h);
    press(&mut h, NamedKey::ArrowDown);
    let at = centre(row_rect(&h, "r3"));
    h.app_mut().modal = true;
    h.render();
    ok(&h, "modal mở");
    assert_ne!(h.focused(), Some(list_id(&h)));
    press(&mut h, NamedKey::ArrowDown);
    assert_eq!(active(&h).as_deref(), Some("r1"));
    h.click_at(at);
    assert!(!h.app().log.contains(&Msg::Select("r3".into())));
    h.app_mut().modal = false;
    h.render();
    assert_eq!(h.focused(), Some(list_id(&h)), "focus trả về danh sách");
    press(&mut h, NamedKey::ArrowDown);
    assert_eq!(active(&h).as_deref(), Some("r2"));
}

#[test]
fn a_disabled_virtual_list_disables_every_materialized_row() {
    let mut app = App::flat(10_000);
    app.disabled = true;
    let mut h = harness(app);
    let at = centre(row_rect(&h, "r3"));
    h.click_at(at);
    wheel(&mut h, -50.0);
    h.click_at(at);
    assert_eq!(h.app().log, []);
    assert_eq!(h.focused(), None);
    assert_eq!(h.interactive_ids(), []);
    h.press("Tab");
    assert_eq!(h.focused(), None);
}

// ---------------------------------------------------------------------------------------------
// Dữ liệu đổi
// ---------------------------------------------------------------------------------------------

#[test]
fn inserting_rows_above_keeps_the_active_item_by_key() {
    let mut h = harness(App::rows(1_000));
    focus_list(&mut h);
    for _ in 0..5 {
        press(&mut h, NamedKey::ArrowDown);
    }
    h.app_mut().edit(|rows| {
        for i in 0..3 {
            rows.insert(
                0,
                Row::Item {
                    key: format!("new{i}"),
                    header: None,
                },
            );
        }
    });
    h.render();
    ok(&h, "chèn phía trên");
    assert_eq!(active(&h).as_deref(), Some("r5"));
    let row = row_rect(&h, "r5");
    assert_eq!(row.origin.y, 8.0 * ROW);
    assert_eq!(rings(&mut h), [row], "vòng theo hàng đã dời");
    press(&mut h, NamedKey::ArrowDown);
    assert_eq!(active(&h).as_deref(), Some("r6"));
}

#[test]
fn deleting_rows_in_the_middle_keeps_the_active_key_with_and_without_index_of() {
    for index_of in [
        IndexOf::None,
        IndexOf::Good,
        IndexOf::OutOfRange,
        IndexOf::Wrong,
    ] {
        let mut app = App::rows(1_000);
        app.index_of = index_of;
        let mut h = harness(app);
        focus_list(&mut h);
        press(&mut h, NamedKey::End);
        h.app_mut().edit(|rows| {
            rows.drain(300..500);
        });
        h.render();
        ok(&h, "xoá 200 hàng");
        assert_eq!(active(&h).as_deref(), Some("r999"));
        let scans = u64::from(index_of != IndexOf::Good);
        assert_eq!(stats(&h).virtual_key_scans, scans);
        press(&mut h, NamedKey::ArrowUp);
        assert_eq!(active(&h).as_deref(), Some("r998"));
    }
}

#[test]
fn deleting_the_active_row_falls_back_to_first_selected_then_the_first_row() {
    for (selected, want) in [(Some("r700"), "r700"), (None, "r0")] {
        let mut app = App::rows(1_000);
        app.selected = selected.map(str::to_owned);
        let mut h = harness(app);
        focus_list(&mut h);
        press(&mut h, NamedKey::End);
        h.app_mut().edit(|rows| {
            rows.pop();
        });
        h.render();
        ok(&h, "xoá hàng hoạt động");
        assert_eq!(active(&h).as_deref(), Some(want));
    }
}

#[test]
fn deleting_or_moving_the_active_row_scans_key_of_but_never_calls_row() {
    let mut h = harness(App::rows(10_000));
    // Hàng hoạt động 5.000: nhấp gần đó rồi dùng phím, rồi cuộn về đầu.
    drag_thumb(&mut h, 5_000.0 * ROW);
    let near = window(&h).start + 6;
    h.click(&row_id(&h, &format!("r{near}")));
    let key = if near < 5_000 {
        NamedKey::ArrowDown
    } else {
        NamedKey::ArrowUp
    };
    for _ in 0..near.abs_diff(5_000) {
        press(&mut h, key);
    }
    assert_eq!(active(&h).as_deref(), Some("r5000"));
    h.app_mut().selected = Some("r20".into());
    h.render();
    wheel(&mut h, 20_000.0);
    assert_eq!(offset(&h), 0.0);
    take_calls(&h);

    // (a) Dời nó tới 9.500.
    h.app_mut().edit(|rows| {
        let row = rows.remove(5_000);
        rows.insert(9_500, row);
    });
    h.render();
    ok(&h, "dời hàng hoạt động");
    assert_eq!(active(&h).as_deref(), Some("r5000"));
    let (calls, frame) = (take_calls(&h), stats(&h));
    let rows = window(&h);
    assert_eq!(frame.virtual_key_scans, 1);
    assert!(
        calls.key_of.len() <= 2 * 4_500 + rows.len() + 2,
        "{} lời gọi key_of",
        calls.key_of.len()
    );
    assert_eq!(frame.key_of_calls, calls.key_of.len() as u64);
    assert!(
        calls.row.iter().all(|i| rows.contains(i)),
        "{:?}",
        calls.row
    );
    assert_eq!(frame.row_calls, calls.row.len() as u64);

    // (b) Xoá nó: về mục đang chọn đầu tiên.
    h.app_mut().edit(|rows| {
        rows.remove(9_500);
    });
    h.render();
    ok(&h, "xoá hàng hoạt động");
    assert_eq!(active(&h).as_deref(), Some("r20"));
    let calls = take_calls(&h);
    assert_eq!(stats(&h).virtual_key_scans, 1);
    assert!(calls.row.iter().all(|i| window(&h).contains(i)));

    // (c) Con lăn không quét.
    wheel(&mut h, -100.0);
    ok(&h, "con lăn");
    assert_eq!(stats(&h).virtual_key_scans, 0);
}

#[test]
fn shrinking_total_clamps_the_offset_and_the_window() {
    let mut h = harness(App::rows(10_000));
    focus_list(&mut h);
    press(&mut h, NamedKey::End);
    h.app_mut().edit(|rows| rows.truncate(50));
    h.render();
    ok(&h, "còn 50 hàng");
    assert_eq!(offset(&h), 50.0 * ROW - VIEW_H);
    assert_eq!(window(&h).end, 50);
    assert_eq!(active(&h).as_deref(), Some("r0"));
    h.app_mut().edit(|rows| rows.truncate(5));
    h.render();
    ok(&h, "còn 5 hàng");
    assert_eq!((offset(&h), window(&h)), (0.0, 0..5));
}

#[test]
fn row_is_called_only_for_materialized_rows_and_the_active_row() {
    let mut h = harness(App::flat(10_000));
    let seen = take_calls(&h);
    assert_eq!(seen.row, window(&h).collect::<Vec<_>>(), "khung đầu");
    focus_list(&mut h);
    take_calls(&h);
    press(&mut h, NamedKey::ArrowDown);
    let frame = take_calls(&h);
    assert_eq!(frame.row, window(&h).collect::<Vec<_>>(), "↓ chỉ dựng M");
    wheel(&mut h, -300.0);
    let frame = take_calls(&h);
    assert_eq!(
        frame.row,
        window(&h).collect::<Vec<_>>(),
        "con lăn chỉ dựng M"
    );
    h.send_before_redraw(key_event(NamedKey::Enter, ButtonState::Pressed));
    assert_eq!(
        take_calls(&h).row,
        [1],
        "Enter đọc đúng hàng hoạt động, trước khung"
    );
}

// ---------------------------------------------------------------------------------------------
// Hợp đồng lỗi (E1, E2, E3)
// ---------------------------------------------------------------------------------------------

/// Đặt khoá của hàng `at` bằng khoá của hàng liền sau nó.
fn clash(h: &mut Harness<App>, at: usize) {
    h.app_mut().edit(|rows| {
        let key = rows[at + 1].key().to_owned();
        rows[at] = Row::Item { key, header: None };
    });
}

/// E1 (D1: khoá trùng chỉ bị phát hiện trong dải có node).
#[test]
fn duplicate_keys_in_the_window_keep_the_last_good_frame() {
    let mut h = harness(App::rows(10_000));
    clash(&mut h, 5_000);
    h.render();
    ok(&h, "trùng khoá ngoài dải: không thấy");
    let (keys, layout) = (built_keys(&h), h.layout().clone());
    clash(&mut h, 3);
    h.render();
    assert_eq!(duplicate(&last_error(&h)), Some("r4"));
    assert_eq!(built_keys(&h), keys);
    assert_eq!(*h.layout(), layout, "layout của khung tốt trước");
    assert!(layout_was_stale(&mut h));
    h.app_mut().data = Data::items(10_000);
    h.render();
    ok(&h, "dữ liệu đã sửa");
}

/// E2: vật chất hoá khi cuộn gặp khoá trùng.
#[test]
fn a_duplicate_key_found_while_scrolling_marks_the_layout_stale() {
    let mut h = harness(App::rows(10_000));
    clash(&mut h, 60);
    h.render();
    ok(&h, "trùng khoá ngoài dải");
    let (keys, views) = (built_keys(&h), h.view_count());
    for _ in 0..100 {
        if last_error(&h).is_some() {
            break;
        }
        wheel(&mut h, -5.0);
    }
    assert_eq!(duplicate(&last_error(&h)), Some("r61"));
    assert_eq!(h.view_count(), views);
    let good = window(&h);
    assert!(good.end <= 61, "{good:?}");
    assert_ne!(built_keys(&h), keys, "đã cuộn vài lần");
    let stored = stored_offset(&h);
    assert!(stored > offset(&h), "runtime giữ độ lệch của con lăn");
    assert!(layout_was_stale(&mut h));
    // Không có con lăn nào nữa: yêu cầu layout lại còn đó và lại lỗi.
    h.render();
    assert_eq!(duplicate(&last_error(&h)), Some("r61"));
    assert_eq!(stored_offset(&h), stored);
    wheel(&mut h, 500.0);
    ok(&h, "cuộn về đầu");
    assert!(!layout_was_stale(&mut h));
}

/// E3: khoá trùng chỉ nằm trong dải của lần sửa.
#[test]
fn a_duplicate_key_only_in_the_correction_range_keeps_the_first_apply() {
    let mut h = harness(App::rows(10_000));
    focus_list(&mut h);
    clash(&mut h, 9_997);
    h.render();
    ok(&h, "trùng khoá ngoài dải");
    let rows = window(&h);
    let failed = |h: &Harness<App>, active_key: &str| {
        assert_eq!(duplicate(&last_error(h)), Some("r9998"));
        assert_eq!(window(h), rows, "cây của lần áp đầu");
        assert_eq!((offset(h), stored_offset(h)), (0.0, 0.0), "đã khôi phục");
        assert_eq!(active(h).as_deref(), Some(active_key));
        let ids = h.interactive_ids();
        assert_eq!(ids.len(), 1 + 10, "danh sách và 10 hàng thấy được: {ids:?}");
    };
    h.send(key_event(NamedKey::End, ButtonState::Pressed));
    failed(&h, "r9999");
    let frame = stats(&h);
    assert_eq!((frame.applies, frame.layout_passes), (1, 1));
    assert_eq!(frame.rebuilds, 1, "khung được chốt");
    h.send(key_event(NamedKey::End, ButtonState::Released));
    assert!(!layout_was_stale(&mut h), "layout khớp cây đã áp");
    assert_eq!(duplicate(&last_error(&h)), Some("r9998"), "lỗi còn đó");

    // (a) ↑: lại E3.
    press(&mut h, NamedKey::ArrowUp);
    failed(&h, "r9998");
    // (b) Con lăn: vùng đầu danh sách hợp lệ.
    wheel(&mut h, -1.0);
    ok(&h, "con lăn");
    assert!(offset(&h) > 0.0);
    // (c) Dữ liệu được sửa rồi End.
    h.app_mut().data = Data::items(10_000);
    h.render();
    press(&mut h, NamedKey::End);
    ok(&h, "End");
    assert_eq!(active(&h).as_deref(), Some("r9999"));
    assert_eq!(offset(&h), scroll_info(&h).max_offset);
}

#[test]
fn a_key_of_that_disagrees_with_row_is_a_named_error() {
    let mut h = harness(App::flat(10_000));
    h.app_mut().lie_at = Some(2);
    h.render();
    let error = UiError::VirtualList(VirtualListError::KeyMismatch { index: 2 });
    assert_eq!(last_error(&h), Some(error.clone()));
    assert!(error.to_string().contains("key_of(2)"), "{error}");
    assert!(std::error::Error::source(&error).is_some());
    h.app_mut().lie_at = Some(60);
    h.render();
    ok(&h, "lệch ngoài dải: không thấy");
    for _ in 0..100 {
        if last_error(&h).is_some() {
            break;
        }
        wheel(&mut h, -5.0);
    }
    assert_eq!(
        last_error(&h),
        Some(UiError::VirtualList(VirtualListError::KeyMismatch {
            index: 60
        }))
    );
    h.render();
    assert!(last_error(&h).is_some(), "vẽ xong không xoá lỗi dựng khung");
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "first_selected")]
fn first_selected_that_disagrees_with_the_rows_panics_in_debug() {
    let mut app = App::flat(100);
    app.selected = Some("r3".into());
    app.first = Some(None);
    harness(app);
}

// ---------------------------------------------------------------------------------------------
// Miền đầu vào
// ---------------------------------------------------------------------------------------------

#[test]
fn row_heights_below_min_target_or_not_finite_are_clamped_to_min_target() {
    for bad in [0.0, -5.0, f32::NAN, f32::INFINITY, 10.0] {
        let mut app = App::flat(1_000);
        app.height = RowHeight::Fixed(bad);
        let mut h = harness(app);
        check(&h, 24.0, 4, &format!("Fixed({bad})"));
        assert_eq!(list_node(&h).rect.size.height, 24_000.0);
        focus_list(&mut h);
        press(&mut h, NamedKey::End);
        check(&h, 24.0, 4, &format!("Fixed({bad}), End"));
        let row = row_rect(&h, "r999");
        assert_eq!(rings(&mut h), [row]);
    }
}

#[test]
fn a_row_height_above_max_dimension_is_clamped() {
    let mut app = App::flat(1_000);
    app.height = RowHeight::Fixed(f32::MAX);
    let mut h = harness(app);
    assert_eq!(last_error(&h), None);
    assert_eq!(window(&h), 0..1, "một hàng đã cao bằng giới hạn");
    focus_list(&mut h);
    press(&mut h, NamedKey::End);
    assert_eq!(active(&h).as_deref(), Some("r0"));
}

/// Theme của app đặt `min_target` dương cực nhỏ: sàn chiều cao hàng vẫn là 1 dp, nên số hàng có node bị chặn theo chiều cao
/// vùng nhìn (I2 với `h_eff = 1`), không phải theo số hàng (Codex uvlist-r1).
#[test]
fn a_theme_min_target_below_one_dp_still_bounds_the_built_rows() {
    let mut app = App::flat(100_000);
    app.height = RowHeight::Fixed(f32::MIN_POSITIVE);
    app.min_target = Some(f32::MIN_POSITIVE);
    let mut h = harness(app);
    check(&h, 1.0, 4, "khung đầu");
    assert_eq!(list_node(&h).rect.size.height, 100_000.0);
    wheel(&mut h, -2_000.0);
    check(&h, 1.0, 4, "cuộn");
    assert!(window(&h).start > 0, "con lăn đã cuộn khỏi hàng đầu");
}

#[test]
fn a_huge_overscan_is_capped_at_64() {
    let mut app = App::flat(10_000);
    app.overscan = Some(usize::MAX);
    let mut h = harness(app);
    check(&h, ROW, 64, "khung đầu");
    assert_eq!(window(&h), 0..15 + 64);
    wheel(&mut h, -2_000.0);
    check(&h, ROW, 64, "cuộn");
    assert!((10 + 128..=10 + 131).contains(&window(&h).len()));
}

#[test]
fn an_overscan_of_zero_still_builds_one_row_around_the_window() {
    let mut app = App::flat(10_000);
    app.overscan = Some(0);
    let mut h = harness(app);
    wheel(&mut h, -50.0);
    check(&h, ROW, 1, "cuộn");
    let first = (offset(&h) / ROW).floor() as usize;
    assert!(window(&h).start < first);
}

#[test]
fn total_zero_has_no_rows_no_active_item_and_keys_do_nothing() {
    let mut h = harness(App::rows(10_000));
    focus_list(&mut h);
    press(&mut h, NamedKey::End);
    let full = h.app().data.clone();
    h.app_mut().data = Data::Synthetic(0);
    h.render();
    ok(&h, "rỗng");
    assert_eq!((window(&h), active(&h), offset(&h)), (0..0, None, 0.0));
    take_calls(&h);
    for key in [NamedKey::ArrowDown, NamedKey::End, NamedKey::Enter] {
        press(&mut h, key);
    }
    h.press("Tab");
    assert_eq!(h.app().log, []);
    let calls = take_calls(&h);
    assert_eq!((calls.row.len(), calls.key_of.len()), (0, 0));
    h.app_mut().data = full;
    h.app_mut().edit(|rows| rows.truncate(10));
    h.render();
    ok(&h, "10 hàng");
    assert_eq!((window(&h), active(&h).as_deref()), (0..10, Some("r0")));
}

#[test]
fn a_total_beyond_max_dimension_is_clamped_and_end_reaches_the_last_reachable_row() {
    let mut h = harness(App::flat(usize::MAX));
    focus_list(&mut h);
    press(&mut h, NamedKey::End);
    assert_eq!(last_error(&h), None);
    assert_eq!(active(&h).as_deref(), Some("r357141"));
    assert_eq!(window(&h).end, 357_142);
    press(&mut h, NamedKey::ArrowDown);
    assert_eq!(active(&h).as_deref(), Some("r357141"));
    let calls = take_calls(&h);
    let max = calls.row.iter().chain(&calls.key_of).max();
    assert_eq!(max, Some(&357_141));
}

#[test]
fn out_of_range_index_of_and_first_selected_are_ignored() {
    let mut app = App::rows(1_000);
    app.index_of = IndexOf::OutOfRange;
    app.first = Some(Some(1_000));
    let mut h = harness(app);
    focus_list(&mut h);
    assert_eq!(active(&h).as_deref(), Some("r0"));
    press(&mut h, NamedKey::End);
    h.app_mut().edit(|rows| {
        rows.pop();
    });
    h.render();
    ok(&h, "xoá hàng cuối");
    assert_eq!(active(&h).as_deref(), Some("r0"));
}

#[test]
fn children_added_to_a_virtual_list_are_dropped() {
    struct Extra;
    impl Ui for Extra {
        type Msg = Msg;
        fn update(&mut self, _: Msg) {}
        fn view(&self) -> Element<Msg> {
            Element::column(vec![
                Element::virtual_list(App::flat(3).description())
                    .with_key("list")
                    .with_child(Element::label("thừa")),
            ])
        }
    }
    let h = Harness::new(Extra, VIEWPORT);
    let tags: Vec<_> = h.layout().nodes().iter().map(|n| n.tag).collect();
    assert_eq!(tags[2..], ["list_entry"; 3]);
}

// ---------------------------------------------------------------------------------------------
// Chuẩn nhìn và golden
// ---------------------------------------------------------------------------------------------

fn assert_clean(list: &DisplayList, theme: &Theme) {
    let contrast = audit_text_contrast(list, theme.colors.background);
    assert!(contrast.is_empty(), "tương phản: {contrast:?}");
    let sizes = audit_text_sizes(list, 12.0);
    assert!(sizes.is_empty(), "cỡ chữ: {sizes:?}");
}

/// Danh sách có nhóm ở trạng thái của golden: mục `g0-2` đang chọn, hàng hoạt động ngay dưới nó.
fn showcase(dark: bool) -> Harness<App> {
    let mut app = groups(&[(5, false), (7, true), (9_000, false)]);
    app.dark = dark;
    app.selected = Some("g0-2".into());
    let mut h = harness(app);
    focus_list(&mut h);
    press(&mut h, NamedKey::ArrowDown);
    ok(&h, "danh sách có nhóm");
    h
}

#[test]
fn touch_targets_contrast_and_text_sizes_pass_in_both_themes() {
    for dark in [false, true] {
        let mut h = showcase(dark);
        let theme = h.app().theme();
        let list = h.render().clone();
        assert_clean(&list, &theme);
        let issues = audit_targets(h.ui_app(), &h.interactive_ids(), theme.controls.min_target);
        assert!(issues.is_empty(), "vùng bấm: {issues:?}");
        assert_eq!(h.interactive_ids().len(), 11, "danh sách và 10 hàng");
    }
}

fn golden(name: &str, h: &mut Harness<App>) {
    let theme = h.app().theme();
    let list = h.render().clone();
    assert_clean(&list, &theme);
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden/virtual_list")
        .join(format!("{name}.txt"));
    assert_golden(path, &dump_display_list(&list));
}

#[test]
fn golden_top_light_and_dark() {
    golden("top_light", &mut showcase(false));
    golden("top_dark", &mut showcase(true));
}

#[test]
fn golden_row_9000_light() {
    let mut app = App::flat(10_000);
    app.selected = Some("r9000".into());
    let mut h = harness(app);
    focus_list(&mut h);
    ok(&h, "Tab đưa mục đang chọn vào khung");
    assert_eq!(active(&h).as_deref(), Some("r9000"));
    golden("row_9000_light", &mut h);
}
