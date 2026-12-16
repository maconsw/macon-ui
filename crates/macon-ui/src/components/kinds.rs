//! Kiểu mô tả của các widget là dữ liệu của [`ElementKind`](crate::components::ElementKind): struct, builder và phương
//! thức thuần trên mô tả. Đo, vẽ, hit-test và xử lý sự kiện ở `crate::widgets::<tên>`, nơi cũng re-export kiểu mô tả ở
//! đường dẫn công khai của nó.

pub(crate) mod canvas;
pub(crate) mod list;
pub(crate) mod modal;
pub(crate) mod tabs;
pub(crate) mod text_area;
pub(crate) mod text_input;
