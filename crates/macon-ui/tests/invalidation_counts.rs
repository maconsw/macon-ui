//! Bộ đếm bit invalidation của đường dựng lại (U-R2, `UiFrameStats::{nodes_classified, nodes_removed, bit_counts}`) trên
//! cây 10.001 widget, qua API công khai: cây không đổi được so ở mọi nút mà không sinh bit nào và không cấp nút; mỗi
//! thay đổi sinh đúng số bit tính tay từ bảng QĐ-2 của ADR 0017. Thuần CPU (`FakeHost`), không đo thời gian.

use macon_ui::app::{EventScope, UiApp};
use macon_ui::components::Element;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::runtime::Ui;
use macon_ui::testing::FakeHost;
use macon_ui::themes::ColorRole;

/// Số hàng; mỗi hàng 4 widget (hàng, nhãn, nút, nhãn), cộng gốc: 10.001 widget.
const ROWS: usize = 2_500;
const N: u64 = (ROWS * 4 + 1) as u64;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Msg {
    Tick,
    Extra(bool),
    Panel(bool),
    Color(bool),
}

#[derive(Default)]
struct Rows {
    extra: bool,
    /// Hàng giữa là `panel` thay vì `row` (đổi loại: hàng và ba con bị đặt lại).
    panel: bool,
    /// Nhãn đầu của hàng 0 có màu chữ tường minh.
    color: bool,
}

impl Ui for Rows {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Tick => {}
            Msg::Extra(on) => self.extra = on,
            Msg::Panel(on) => self.panel = on,
            Msg::Color(on) => self.color = on,
        }
    }

    fn view(&self) -> Element<Msg> {
        let row = |i: usize| {
            let mut first = Element::label(format!("hàng {i}"));
            if self.color && i == 0 {
                first = first.color(ColorRole::Error);
            }
            let kids = vec![
                first,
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

/// (số nút được so, số đời kết thúc, số nút cấp mới, (PAINT, COMPOSITE, LAYOUT, STRUCTURE)).
type Counted = (u64, u64, u64, (u64, u64, u64, u64));

fn counted(app: &UiApp<Rows>) -> Counted {
    assert!(app.last_error().is_none(), "{:?}", app.last_error());
    let s = app.frame_stats();
    let b = s.bit_counts;
    (
        s.nodes_classified,
        s.nodes_removed,
        s.node_allocs,
        (b.paint, b.composite, b.layout, b.structure),
    )
}

/// Một khung sau `post([msg])` trong `App::event` của khung trước (`scope`); `scope` thành scope của khung này.
fn frame(app: &mut UiApp<Rows>, host: &mut FakeHost, scope: &mut EventScope, msg: Msg) -> Counted {
    app.post(*scope, [msg], host);
    *scope = app.handle(PlatformEvent::RedrawRequested, host);
    counted(app)
}

#[test]
fn bit_counts_of_a_10k_tree_follow_each_change() {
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
    assert_eq!(
        counted(&app),
        (0, 0, N, (N, 0, N, N)),
        "khung đầu: mọi nút là đời mới"
    );

    for _ in 0..3 {
        assert_eq!(
            frame(&mut app, &mut host, &mut scope, Msg::Tick),
            (N, 0, 0, (0, 0, 0, 0)),
            "cây không đổi: mọi nút được so, không bit"
        );
    }
    assert_eq!(
        frame(&mut app, &mut host, &mut scope, Msg::Color(true)),
        (N, 0, 0, (1, 0, 0, 0)),
        "màu một nhãn: PAINT trên nhãn đó"
    );
    assert_eq!(
        frame(&mut app, &mut host, &mut scope, Msg::Extra(true)),
        (N, 0, 4, (4, 0, 4, 5)),
        "thêm một hàng: STRUCTURE trên cột, 4 đời mới"
    );
    assert_eq!(
        frame(&mut app, &mut host, &mut scope, Msg::Extra(false)),
        (N, 4, 0, (0, 0, 0, 1)),
        "bỏ hàng: STRUCTURE trên cột, 4 đời kết thúc"
    );
    assert_eq!(
        frame(&mut app, &mut host, &mut scope, Msg::Panel(true)),
        (N - 4, 4, 4, (4, 0, 4, 4)),
        "đổi loại một hàng: hàng và ba con là đời mới, đời cũ kết thúc; cột giữ dãy khoá con"
    );
    assert_eq!(
        frame(&mut app, &mut host, &mut scope, Msg::Tick),
        (N, 0, 0, (0, 0, 0, 0))
    );

    // Khung chỉ vẽ (không có thay đổi nào): không so nút nào, không bit.
    app.handle(PlatformEvent::RedrawRequested, &mut host);
    assert_eq!(counted(&app), (0, 0, 0, (0, 0, 0, 0)));
}
