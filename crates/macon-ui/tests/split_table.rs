//! Mẫu "bảng có cột kéo được" ghi ở `widgets::split` và `examples/split.rs` (U-SPLIT S5): tiêu đề là `split_pane`, mỗi hàng là
//! `Element::row` thường dùng lại các cỡ của tiêu đề, và hai bên phải thẳng cột.

use macon_ui::components::Element;
use macon_ui::engine::geometry::{Point, Rect, Size};
use macon_ui::engine::input::{ButtonState, PointerButton};
use macon_ui::engine::platform::PlatformEvent;
use macon_ui::layouts::Length;
use macon_ui::runtime::Ui;
use macon_ui::testing::Harness;
use macon_ui::widgets::split::{Pane, SplitPane};

/// Cột co giãn duy nhất.
const FLEXIBLE: usize = 1;
const MIN: f32 = 60.0;

struct Table {
    cols: Vec<f32>,
}

impl Ui for Table {
    type Msg = Vec<f32>;

    fn update(&mut self, cols: Vec<f32>) {
        self.cols = cols;
    }

    fn view(&self) -> Element<Vec<f32>> {
        let header = self.cols.iter().enumerate().map(|(i, &size)| {
            let title = Element::label(format!("Cột {i}"));
            let pane = if i == FLEXIBLE {
                Pane::fill(title, size)
            } else {
                Pane::fixed(title, size)
            };
            pane.min(MIN)
        });
        let header = SplitPane::row(header.collect(), |cols| cols).live(true);
        let gap = self.theme().controls.splitter_size;
        let mut lines = vec![Element::split_pane(header).height(Length::Hug)];
        for line in 0..3 {
            let cells = self.cols.iter().enumerate().map(|(i, &size)| {
                let width = if i == FLEXIBLE {
                    Length::Fill(size)
                } else {
                    Length::Fixed(size)
                };
                Element::label(format!("{line}.{i}"))
                    .width(width)
                    .min_size(Size::new(MIN, 0.0))
            });
            let cells = Element::row(cells.collect()).gap(gap);
            lines.push(cells.width(Length::Fill(1.0)));
        }
        Element::column(lines).width(Length::Fill(1.0))
    }
}

/// `(x, bề ngang)` của các con ở chỗ chẵn (tiêu đề: các ô) hay mọi con (hàng) của nút `parent`.
fn spans(h: &Harness<Table>, parent: usize, step: usize) -> Vec<(f32, f32)> {
    let kids = h.layout().nodes().iter();
    let kids = kids.filter(|node| node.parent == Some(parent));
    let span = |rect: Rect| (rect.origin.x, rect.size.width);
    kids.step_by(step).map(|node| span(node.rect)).collect()
}

fn assert_lined_up(h: &Harness<Table>, what: &str) {
    let nodes = h.layout().nodes();
    let header = nodes.iter().position(|n| n.tag == "split_pane");
    let header = spans(h, header.expect("tiêu đề"), 2);
    let rows = (0..nodes.len()).filter(|&i| nodes[i].tag == "row");
    let rows: Vec<_> = rows.map(|i| spans(h, i, 1)).collect();
    assert_eq!(rows, vec![header; 3], "{what}");
}

#[test]
fn table_rows_line_up_with_the_header() {
    for scale in [1.0, 1.25, 1.5] {
        let table = Table {
            cols: vec![120.0, 1.0, 90.0, 100.0],
        };
        let builder = Harness::builder(table, Size::new(600.0, 200.0));
        let mut h = builder.scale(scale).start();
        assert_lined_up(&h, "trước lần kéo đầu");
        let button = |state| PlatformEvent::PointerButton {
            button: PointerButton::Primary,
            state,
            position: Point::new(124.0, 5.0),
        };
        h.send(button(ButtonState::Pressed));
        for x in [131.7, 160.2, 20.0, 143.3] {
            let position = Point::new(x, 5.0);
            h.send(PlatformEvent::PointerMoved { position });
            assert_lined_up(&h, "đang kéo");
        }
        assert_ne!(h.app().cols[0], 120.0, "lần kéo có đổi cỡ");
        h.send(button(ButtonState::Released));
        assert_lined_up(&h, "sau khi kéo");
        for width in [471.3, 813.9] {
            h.send(PlatformEvent::Resized {
                size: Size::new(width, 200.0),
                scale_factor: scale,
            });
            assert_lined_up(&h, "sau khi đổi cỡ cửa sổ");
        }
    }
}
