//! Bộ đếm tất định của đường dựng lại (`UiApp::frame_stats`) trên cây 10.000 widget: dựng lại với cây không đổi không
//! cấp nút nào; thêm, bỏ, đổi loại một hàng cấp đúng số nút của thay đổi. Thuần CPU (`FakeHost`), không đo thời gian.

use macon_ui::app::{EventScope, UiApp};
use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::runtime::Ui;
use macon_ui::testing::FakeHost;

/// Số hàng; mỗi hàng 4 widget (hàng, nhãn, nút, nhãn), cộng gốc: 10.001 widget.
const ROWS: usize = 2_500;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Msg {
    Tick,
    Extra(bool),
    Panel(bool),
}

#[derive(Default)]
struct Rows {
    extra: bool,
    /// Hàng giữa là `panel` thay vì `row` (đổi loại: hàng và ba con bị đặt lại).
    panel: bool,
}

impl Ui for Rows {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Tick => {}
            Msg::Extra(on) => self.extra = on,
            Msg::Panel(on) => self.panel = on,
        }
    }

    fn view(&self) -> Element<Msg> {
        let row = |i: usize| {
            let kids = vec![
                Element::label(format!("hàng {i}")),
                Element::button("Mở", Msg::Tick),
                Element::label("chú thích"),
            ];
            let row = if self.panel && i == ROWS / 2 {
                Element::panel(kids)
            } else {
                Element::row(kids)
            };
            row.with_key(format!("r{i}"))
        };
        let mut rows: Vec<Element<Msg>> = (0..ROWS).map(row).collect();
        if self.extra {
            rows.insert(ROWS / 3, row(ROWS));
        }
        Element::column(rows)
    }
}

/// Một khung sau `post([msg])` trong `App::event` của khung trước (`scope`); `scope` thành scope của khung này.
fn frame(
    app: &mut UiApp<Rows>,
    host: &mut FakeHost,
    scope: &mut EventScope,
    msg: Msg,
) -> (u64, u64, u64, u64) {
    app.post(*scope, [msg], host);
    *scope = app.handle(PlatformEvent::RedrawRequested, host);
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    let s = app.frame_stats();
    (s.view_calls, s.rebuilds, s.nodes_reconciled, s.node_allocs)
}

#[test]
fn rebuilding_an_unchanged_10k_tree_allocates_no_nodes() {
    let mut app = UiApp::new(Rows::default());
    let mut host = FakeHost::new();
    app.handle(
        PlatformEvent::Resized {
            size: Size::new(1280.0, 800.0),
            scale_factor: 1.0,
        },
        &mut host,
    );
    let mut scope = app.handle(PlatformEvent::RedrawRequested, &mut host);
    let n = (ROWS * 4 + 1) as u64;
    let first = app.frame_stats();
    assert_eq!(
        (first.rebuilds, first.node_allocs),
        (1, n),
        "khung đầu cấp mọi nút"
    );

    for _ in 0..5 {
        assert_eq!(
            frame(&mut app, &mut host, &mut scope, Msg::Tick),
            (1, 1, n, 0),
            "cây không đổi"
        );
    }
    assert_eq!(
        frame(&mut app, &mut host, &mut scope, Msg::Extra(true)),
        (1, 1, n + 4, 4),
        "thêm một hàng: 4 nút mới"
    );
    assert_eq!(
        frame(&mut app, &mut host, &mut scope, Msg::Extra(false)),
        (1, 1, n, 0),
        "bỏ hàng: không cấp nút"
    );
    assert_eq!(
        frame(&mut app, &mut host, &mut scope, Msg::Panel(true)),
        (1, 1, n, 4),
        "đổi loại một hàng: hàng và ba con được cấp lại"
    );
    assert_eq!(
        frame(&mut app, &mut host, &mut scope, Msg::Tick),
        (1, 1, n, 0)
    );

    // Khung chỉ vẽ (không có thay đổi nào): không dựng lại.
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    let idle = app.frame_stats();
    assert_eq!(
        (idle.view_calls, idle.rebuilds, idle.node_allocs),
        (0, 0, 0)
    );
}
