//! Kiểu mô tả của các widget là dữ liệu của [`ElementKind`](crate::components::ElementKind): struct, builder và phương
//! thức thuần trên mô tả. Đo, vẽ, hit-test và xử lý sự kiện ở `crate::widgets::<tên>`, nơi cũng re-export kiểu mô tả ở
//! đường dẫn công khai của nó.
//!
//! Ngoại lệ: `Canvas::emit` gọi bộ nhận sự kiện của app (`on_event`). Nó chỉ chuyển tiếp lời gọi; chọn đích, đổi sự kiện và
//! thời điểm gọi là việc của `crate::dispatch` (`call_receiver`, chỗ gọi duy nhất ngoài test).

pub(crate) mod canvas;
pub(crate) mod checkbox;
pub(crate) mod dock;
pub(crate) mod image;
pub(crate) mod list;
pub(crate) mod menu;
pub(crate) mod modal;
pub(crate) mod popup;
pub(crate) mod progress;
pub(crate) mod radio;
pub(crate) mod rich_text;
pub(crate) mod slider;
pub(crate) mod split;
pub(crate) mod switch;
pub(crate) mod table;
pub(crate) mod tabs;
pub(crate) mod text_area;
pub(crate) mod text_input;
pub(crate) mod virtual_list;
