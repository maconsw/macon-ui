# U-CURSORS: con trỏ đổi cỡ cột và hàng trên vạch chia (issue #93)

`dispatch/split.rs::cursor_for` trả `CursorIcon::ColResize` cho `SplitAxis::Row` (ô là cột, vạch dọc, kéo ngang) và
`CursorIcon::RowResize` cho `SplitAxis::Column` (ô là hàng, vạch ngang, kéo dọc). Vạch của `SplitPane`, tiêu đề `Table` và
`Dock` cùng đi qua hàm này. Không thêm API công khai.

Test: `split_input.rs` (cả hai trục, kể cả khi đang kéo ra khỏi vạch), `table_columns.rs`, `dock.rs`.

## Chưa làm

Issue đòi kiểm tay trên Windows: chưa làm, cần máy thật có màn hình. Test chỉ kiểm hình được báo cho `UiHost`.
