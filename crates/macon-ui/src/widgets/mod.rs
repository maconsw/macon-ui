//! Các widget cụ thể và "điểm nối" để thêm widget mới ít xung đột nhất khi nhiều WP chạy song song.
//!
//! # Quy tắc điểm nối
//! Mỗi widget mới nằm trong **một tệp riêng** `src/widgets/<tên>.rs`, gồm: khối
//! `impl<Msg> Element<Msg> { pub fn <tên>(..) }` (inherent impl đặt được ở module khác trong cùng crate)
//! cùng các hàm `measure`, `paint`, `event` của widget đó. Kiểu mô tả (struct, builder) mà biến thể `ElementKind` mang nằm
//! ở `src/components/kinds/<tên>.rs` (khai báo trong `components/kinds.rs`), và tệp widget `pub use` lại nó: `components`
//! không phụ thuộc `widgets`. State mà runtime giữ giữa các khung nằm ở `src/widget_state.rs` (trường của `WidgetState`) hoặc
//! `src/widget_state/<tên>.rs`: `runtime` cũng không phụ thuộc `widgets`. `tools/check_boundaries.py` kiểm hướng phụ thuộc
//! theo bảng tầng `MODULE_LAYERS` của nó.
//!
//! Ngoài các tệp đó, mỗi WP widget chỉ sửa **đúng 6 chỗ**, mỗi chỗ là thêm ở cuối:
//! 1. một biến thể ở cuối [`ElementKind`](crate::components::ElementKind);
//! 2. một nhánh trong `ElementKind::tag()` (`components.rs`);
//! 3. một nhánh trong hàm `intrinsic_size` (`layouts.rs`);
//! 4. một nhánh trong `match` đặt clip của hàm `layout` (`layouts.rs`);
//! 5. một nhánh trong `match` của `paint.rs`;
//! 6. một nhánh trong `match` của `dispatch.rs`.
//!
//! Chỗ 5 là `match` của `paint.rs` (có từ U4). Chỗ 6 là hàm `behavior_of` của `dispatch.rs` (U6): nhánh trả
//! `Behavior` của widget (nút: phát thông điệp khi nhấp hoặc Enter/Space); widget cần phím hoặc con trỏ riêng
//! thêm biến thể `Behavior` và nhánh ở `handles_key`/`key_action`/`forwards_unhandled`. Cộng thêm một dòng
//! `pub mod <tên>;` ở cuối tệp này. Các `match` ở trên cố ý **không có nhánh `_`** để thiếu nhánh là lỗi biên
//! dịch.
//!
//! Ghi chú thay đổi API vào `changes/<WP>.md` (mỗi WP một tệp), mọi mục `pub` có `///` bắt đầu bằng
//! `Experimental:`, không thêm dependency, không `unsafe`.
//!
//! Lớp phủ bẫy focus `Modal` (`modal.rs`, U-OVERLAY) có struct mô tả và builder riêng.
//!
//! Hiện có phần vẽ của `Panel` (`panel.rs`, cũng dùng cho các vùng chứa và nền của nhãn), `Label` (`label.rs`)
//! và `Button` (`button.rs`): chúng là các biến thể sẵn có của
//! [`ElementKind`](crate::components::ElementKind), nên chưa có struct mô tả hay builder riêng; hàm vẽ là
//! `pub(crate)` và do [`paint`](crate::paint::paint) gọi.
//!
//! `Canvas` (`canvas.rs`, U-CANVAS) có struct mô tả và builder riêng ([`Canvas`](canvas::Canvas)); phần vẽ gọi painter
//! của app qua bộ nhớ đệm theo `WidgetId` (xem tài liệu module `canvas` về hợp đồng "painter không được gọi mỗi khung").
//! `dispatch` (U6) gọi các hàm đổi sự kiện của canvas (`translate`, `ime_area_absolute`...), nên
//! chúng là `pub(crate)`; quy tắc giao sự kiện ở mục "Canvas" của `//!` `dispatch`.
//!
//! [`tabs`] (U-TABS) có struct mô tả riêng (`TabBar`, `Tab`, `StatusBadge`) và logic sự kiện thuần.
//!
//! [`text_input`] (U8b) có struct mô tả riêng ([`TextInput`](text_input::TextInput)), trait đo con trỏ
//! [`CaretMetrics`](text_input::CaretMetrics) và khung đã vẽ của ô (vẽ, hit-test chuột và vùng IME cùng đọc); state
//! soạn thảo (lõi U8a) nằm ở `WidgetState::edit`.
//!
//! [`text_area`] có struct mô tả riêng ([`TextArea`](text_area::TextArea)), ô soạn nhiều dòng trên cùng lõi soạn thảo (chế
//! độ nhiều dòng) và cùng bản đo con trỏ; khung đã vẽ của nó (bảng dòng mềm theo đoạn, chỉ dựng phần thấy được) là nguồn
//! duy nhất của vẽ, hit-test, di chuyển dọc và vùng IME. Cột mong muốn và độ lệch cuộn dọc nằm ở `WidgetState`.
//!
//! `scroll.rs` (U7) là phần riêng của `ScrollView` (cũng là biến thể sẵn có): thanh cuộn, và các bước chốt khung của cuộn;
//! phần layout nằm ở `layouts.rs`, phần input (con lăn, phím, kéo thanh cuộn) ở `dispatch.rs`.
//!
//! `list.rs` (U-LIST) là danh sách có nhóm và mục hoạt động: node `list` (focus được, một điểm dừng Tab) chứa các hàng
//! `list_entry` là con có khoá. Hàng không focus được nhưng là đích con trỏ, nên hit-test, hover, nhấn, modal đều dùng đúng
//! một định nghĩa vùng của `InputIndex`. Hàng hoạt động (`WidgetState::active_item`), vòng focus vẽ trong hàng đó, phím mũi tên
//! và việc cuộn vào khung (qua `ScrollIntent`) nằm ở mục "Danh sách" của `//!` `dispatch`.
//!
//! [`virtual_list`] (U-VIRTUAL-LIST) là danh sách mà chỉ các hàng quanh vùng nhìn có node: `view` trả một node không con, và
//! `UiApp` dựng các hàng `list_entry` (cùng loại với `list.rs`) cho dải hàng suy từ layout.
//!
//! [`split`] (U-SPLIT) là các ô ngăn bằng vạch kéo được: node `split_pane` có con lần lượt là ô, vạch, ô... Vạch là node
//! riêng (`splitter`) nên hit-test, capture, focus và modal dùng đúng `InputIndex` như hàng danh sách.
//!
//! [`checkbox`] (U-CHECKBOX) là ô đánh dấu có nhãn ([`Checkbox`](checkbox::Checkbox)); app giữ trạng thái, widget không có
//! state riêng.
//!
//! [`switch`] (U-FORMS) là công tắc bật/tắt ([`Switch`](switch::Switch)), cùng hợp đồng và cùng màu với `checkbox`.
//!
//! [`progress`] (U-FORMS) là thanh tiến độ xác định ([`ProgressBar`](progress::ProgressBar)); chỉ vẽ, không nhận input.
//!
//! [`radio`] (U-FORMS) là nhóm chọn đúng một mục ([`RadioGroup`](radio::RadioGroup)): node `radio_group` focus được, mỗi mục là một
//! con `radio` không focus được, nên hover, nhấn và vùng bấm của từng mục dùng đúng đường của mọi widget.
//!
//! [`slider`] (U-FORMS) là thanh trượt chọn một số trong một khoảng ([`Slider`](slider::Slider)): kéo bằng chuột hoặc dùng phím.
//!
//! [`dock`] (U-DOCK) là khung bảng ghép được: node `dock` có con là thanh tab, nội dung và vạch của **mọi** ô, xếp phẳng, nên
//! chia hay chuyển một nhóm không đổi id của bảng nào. Vạch là cùng loại node với `split`.
//!
//! [`popup`] (U-POPUP) là lớp phủ neo vào một widget hay một điểm: với `dispatch` nó là một tầng phủ như `Modal`, chỉ khác chỗ
//! đặt nội dung (tính ở `layouts.rs`) và khung vẽ.
//!
//! [`menu`] và [`select`] (U-POPUP) ghép từ widget sẵn có: popup chứa vùng cuộn chứa một node `list`, các mục là hàng
//! `list_entry` riêng (`ListEntry::Menu`, `ListEntry::Separator`). Ô chọn là một nút và một menu neo vào nó.
//!
//! [`tooltip`] (U-CONTEXT-MENU) là chú thích của phần tử bất kỳ: thuộc tính của `Element`, không phải `ElementKind`, nên không có node.
//! Lúc nào hiện do `dispatch::tooltip` quyết; tệp này đặt chỗ và vẽ sau mọi thứ khác.

pub mod button;
pub mod canvas;
pub mod checkbox;
pub mod dock;
pub mod image;
pub mod label;
pub mod list;
pub mod menu;
pub mod modal;
pub mod panel;
pub mod popup;
pub mod progress;
pub mod radio;
pub mod scroll;
pub mod select;
pub mod slider;
pub mod split;
pub mod switch;
pub mod table;
pub mod tabs;
pub mod text_area;
pub mod text_input;
pub mod tooltip;
pub mod virtual_list;
