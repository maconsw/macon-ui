//! `Dock` (experimental, U-DOCK): khung bảng ghép được. Vùng chứa chia lồng nhau, mỗi ô là một nhóm tab.
//!
//! App giữ bố cục trong một [`DockTree`]. [`Element::dock`] vẽ nó và phát [`DockAction`] khi người dùng chọn tab, đóng tab hay kéo
//! vạch; app gọi [`DockTree::apply`] với lệnh nhận được, hoặc bỏ qua để từ chối (ví dụ tệp chưa lưu).
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::id::Key;
//! use macon_ui::widgets::dock::{Dock, DockAction, DockSide, DockTab, DockTarget, DockTree};
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     Dock(DockAction),
//! }
//! // App giữ `tree`; `update`: `Msg::Dock(action) => { self.tree.apply(action).ok(); }`.
//! let mut tree = DockTree::new(["main.rs", "lib.rs"].map(Key::new))?;
//! tree.insert(Key::new("log"), DockTarget::Edge(DockSide::Bottom))?;
//! let view: Element<Msg> = Element::dock(Dock::new(
//!     &tree,
//!     |key| DockTab::new(key.as_str()).closable(true),
//!     |key| Element::label(format!("Nội dung của {}", key.as_str())),
//!     Msg::Dock,
//! ));
//! assert_eq!(view.children().len(), 5, "hai thanh tab, hai nội dung, một vạch");
//! # Ok::<(), macon_ui::widgets::dock::DockError>(())
//! ```
//!
//! # Sắp xếp
//!
//! **Chưa kéo thả được tab.** App tự cho cách chuyển bảng (phím tắt, nút, lệnh) và gọi `apply` với [`DockAction::Move`]:
//! [`DockTarget::Group`] vào một nhóm, [`DockTarget::Beside`] chia đôi một nhóm, [`DockTarget::Edge`] thêm ô ở mép ngoài.
//! [`DockTree::to_spec`] cho dữ liệu trần để app lưu, [`DockTree::from_spec`] dựng lại.
//!
//! # State của bảng
//!
//! Nội dung của mỗi bảng là con trực tiếp của node `dock` với khoá [`dock_panel_key`] (thay khoá mà phần tử nội dung đã có), nên
//! chia, gộp hay chuyển nhóm không đổi id của nó: vị trí cuộn, chữ đang soạn, canvas và focus giữ nguyên. Bảng ở tab **không
//! được chọn** không có trong cây, nên mất state đó khi chuyển tab: app giữ dữ liệu của mình.
//!
//! # Cỡ
//!
//! Mỗi chia giữ tỉ lệ của ô đầu, trong `[0.05, 0.95]`. Không nhóm nào nhỏ hơn [`Dock::min_group`]; khi dock quá nhỏ cho mọi nhóm,
//! hai ô của một chia lấy phần theo tỉ lệ cỡ nhỏ nhất của chúng, và nội dung bị cắt. Cửa sổ nhỏ không làm đổi tỉ lệ app giữ. Mặc
//! định dock `Fill` cả hai trục.
//!
//! # Chuột và bàn phím
//!
//! Vạch dùng đúng quy tắc của [`crate::widgets::split`]: kéo không gọi `view`, một [`DockAction::Resize`] lúc nhả nếu vạch có dời,
//! và bỏ lần kéo khi cửa sổ mất focus, modal mở, dock bị vô hiệu hay chia đó biến mất. Trên vạch đang focus, mũi tên dời 16 dp,
//! Home/End tới hai mép, mỗi lần phát ngay. Tab đi theo thứ tự cây: thanh tab, nội dung, vạch. Phím của thanh tab ở
//! [`crate::widgets::tabs`]; app đưa focus tới một thanh tab bằng [`dock_tabs_key`].
//!
//! Như ô của `split`, mỗi nội dung bị cắt theo ô: cho nó một `padding` ít nhất bằng `Theme::controls.focus_ring_width` để vòng focus
//! của widget sát mép không mất.

use crate::components::kinds::dock::{DockPart, dock_splitter_key};
use crate::components::{Element, ElementKind};

pub use crate::components::kinds::dock::{Dock, DockParts, DockTab, dock_panel_key, dock_tabs_key};
pub use crate::dock_model::{
    DockAction, DockError, DockSide, DockSpec, DockTarget, DockTree, GroupId, SplitId,
};
pub use crate::layout_types::SplitAxis;

impl<Msg> Element<Msg> {
    /// Experimental: Khung bảng ghép được (xem [`crate::widgets::dock`]). Mặc định `Fill` cả hai trục. Con của node theo thứ tự
    /// cây: ô đầu, vạch, ô sau; mỗi nhóm là thanh tab ([`dock_tabs_key`]) rồi nội dung ([`dock_panel_key`]).
    #[must_use]
    pub fn dock(dock: Dock<Msg>) -> Self {
        let Dock {
            parts,
            children,
            empty,
        } = dock;
        let placeholder = empty.filter(|_| children.is_empty());
        let node = Self::new(ElementKind::Dock(parts)).fill();
        let node = children.into_iter().fold(node, |node, part| {
            node.with_child(match part {
                DockPart::Tabs(group, bar) => Self::tab_bar(bar).with_key(dock_tabs_key(group)),
                DockPart::Panel(panel, content) => content.with_key(dock_panel_key(&panel)),
                DockPart::Splitter(split, axis) => {
                    Self::new(ElementKind::Splitter(axis)).with_key(dock_splitter_key(split))
                }
            })
        });
        match placeholder {
            Some(element) => node.with_child(*element),
            None => node,
        }
    }
}
