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
//! Kéo một tab quá 6 dp rồi thả phát một [`DockAction::Move`]. Trong lúc kéo, dock tô chỗ tab sẽ rơi vào và không gọi `view`:
//!
//! - trên một thanh tab: [`DockTarget::Group`], chèn vào chỗ con trỏ (cả trong thanh của chính nó);
//! - giữa nội dung của một nhóm: vào cuối nhóm đó; gần một cạnh của nội dung (một phần tư): [`DockTarget::Beside`], chia đôi nhóm;
//! - sát mép ngoài của dock: [`DockTarget::Edge`], thêm ô ở mép đó.
//!
//! Esc, nhấn nút chuột khác, hay cửa sổ mất focus thì bỏ lần kéo. Thả ở chỗ cũ hoặc ngoài dock thì không phát gì.
//! Giữ tab ở đầu một thanh tab đang tràn thì thanh tự cuộn về phía đó.
//!
//! Thanh tab đang focus mà mất bảng cuối thì focus theo bảng đó sang thanh mới, nếu app áp lệnh ngay.
//!
//! Bàn phím, khi thanh tab đang focus, cho tab đang chọn: Ctrl+Shift+←/→ dời nó một chỗ, quá đầu mút thì sang nhóm trước hay sau và
//! focus đi theo; Alt+Shift+mũi tên tách nó về phía đó của nhóm; Ctrl+Alt+Shift+mũi tên đưa nó ra mép đó của
//! dock. `Ui::on_key` thấy các phím này trước, nên app đổi được. App cũng tự gọi `apply` với [`DockAction::Move`] được (nút, lệnh). WCAG 2.5.7 đòi cách chuyển bằng con trỏ mà không phải kéo: app cấp nó.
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
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::Rect;
use crate::painter::{Painter, scale_alpha};

pub use crate::components::kinds::dock::{Dock, DockParts, DockTab, dock_panel_key, dock_tabs_key};
pub use crate::dock_model::{
    DockAction, DockError, DockSide, DockSpec, DockTarget, DockTree, GroupId, SplitId,
};
pub use crate::layout_types::SplitAxis;

/// Độ đậm của nền hình xem trước.
const PREVIEW_ALPHA: f32 = 0.18;
/// Bề dày (dp) của viền hình xem trước.
const PREVIEW_BORDER: f32 = 2.0;

/// Vẽ chỗ tab đang kéo sẽ rơi vào (`WidgetState::drop_preview`): nền `primary` trong suốt với viền `primary`. Vùng hẹp hơn hai lần
/// viền (vạch chỉ chỗ chèn) thì đặc.
pub(crate) fn paint_preview(painter: &mut Painter<'_>, rect: Rect) {
    let primary = painter.theme.colors.primary;
    let narrow = rect.size.width.min(rect.size.height) <= 2.0 * PREVIEW_BORDER;
    painter.rect(if narrow {
        RectPrimitive::new(rect, primary)
    } else {
        let fill = scale_alpha(primary, PREVIEW_ALPHA);
        RectPrimitive::new(rect, fill).bordered(PREVIEW_BORDER, primary)
    });
}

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
