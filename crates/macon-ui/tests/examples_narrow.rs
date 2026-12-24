//! Cửa sổ hẹp (ui#109), chạy trên chính state của ví dụ `table`: thanh cuộn ngang không đè hàng tiêu đề.

use macon_ui::engine::geometry::Size;
use macon_ui::testing::Harness;

#[allow(dead_code)]
#[path = "../examples/table.rs"]
mod table;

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
