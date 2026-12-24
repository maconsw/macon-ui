//! Cửa sổ hẹp (ui#109), chạy trên chính state của hai ví dụ `split` và `table`: chữ trong ô không tràn sang ô bên, thanh cuộn
//! ngang không đè hàng tiêu đề.

use macon_ui::engine::geometry::Size;
use macon_ui::layouts::LayoutNode;
use macon_ui::testing::Harness;

#[allow(dead_code)]
#[path = "../examples/split.rs"]
mod split;
#[allow(dead_code)]
#[path = "../examples/table.rs"]
mod table;

fn right(node: &LayoutNode) -> f32 {
    node.rect.origin.x + node.rect.size.width
}

#[test]
fn split_example_cell_text_stays_in_its_column() {
    for width in [420.0, 280.0, 960.0] {
        let h = Harness::new(split::demo(), Size::new(width, 300.0));
        let nodes = h.layout().nodes();
        let children =
            |parent: usize| (0..nodes.len()).filter(move |&i| nodes[i].parent == Some(parent));
        let rows: Vec<_> = (0..nodes.len())
            .filter(|&i| nodes[i].tag == "row")
            .collect();
        assert_eq!(rows.len(), 4, "bốn tệp");
        for row in rows {
            let cells: Vec<usize> = children(row).collect();
            for pair in cells.windows(2) {
                let label = if nodes[pair[0]].tag == "label" {
                    pair[0]
                } else {
                    children(pair[0]).next().expect("nhãn trong ô")
                };
                let label = &nodes[label];
                let text_end = label.rect.origin.x + label.measured.width;
                let seen = label
                    .clip
                    .map_or(text_end, |c| text_end.min(c.origin.x + c.size.width));
                let next = nodes[pair[1]].rect.origin.x;
                assert!(
                    seen <= next,
                    "cửa sổ {width}: chữ tới {seen}, ô kế ở {next}"
                );
                assert!(right(&nodes[pair[0]]) <= next, "cửa sổ {width}: ô chồng ô");
            }
        }
    }
}

#[test]
fn table_example_scrollbar_never_covers_the_header() {
    // 133 × 80 dp là cửa sổ 200 × 120 pixel ở tỉ lệ 150%.
    for height in [80.0, 85.0, 86.0, 120.0, 480.0] {
        let h = Harness::new(table::Files::new(), Size::new(133.0, height));
        let nodes = h.layout().nodes();
        let header = nodes
            .iter()
            .find(|n| n.tag == "split_pane")
            .expect("tiêu đề");
        let row = nodes
            .iter()
            .find(|n| n.tag == "scroll_row")
            .expect("vùng cuộn");
        let bar = row.scroll.expect("trạng thái cuộn");
        assert!(bar.max_offset > 0.0, "cao {height}: bảng phải tràn ngang");
        let header_end = header.rect.origin.y + header.rect.size.height;
        if let Some(thumb) = bar.thumb {
            assert!(
                thumb.origin.y >= header_end,
                "cao {height}: con trượt ở {}, tiêu đề tới {header_end}",
                thumb.origin.y
            );
        }
        // Đủ chỗ dưới tiêu đề (48 thanh công cụ + 32 tiêu đề + 6 thanh) thì thanh vẫn còn.
        assert_eq!(bar.thumb.is_some(), height >= 86.0, "cao {height}");
    }
}
