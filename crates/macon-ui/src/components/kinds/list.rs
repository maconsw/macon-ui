//! [`ListEntry`], [`ListItem`], [`ListHeader`]: hàng của danh sách, dữ liệu của `ElementKind::ListEntry`, cùng tên loại của
//! node `list` và của hàng. Đường dẫn công khai là `macon_ui::widgets::list::..`; nhóm (`ListSection`, `ListView`) ở đó.

use crate::callback::Callback;
use crate::components::kinds::menu::MenuItem;
use crate::components::kinds::table::TableRow;
use crate::components::kinds::tabs::StatusBadge;
use crate::engine::geometry::Point;
use crate::id::Key;

/// Tên loại của node `list` (`ElementKind::tag`).
pub(crate) const LIST_TAG: &str = "list";
/// Tên loại của một hàng (`ElementKind::tag`).
pub(crate) const ENTRY_TAG: &str = "list_entry";

/// Experimental: Một mục của danh sách.
///
/// Dựng bằng [`ListItem::new`] và các hàm `secondary`, `leading`, `trailing`, `selected`, `on_activate` (struct
/// `#[non_exhaustive]`: bên ngoài crate không dựng được bằng literal).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ListItem<Msg> {
    /// Khoá của mục, duy nhất trong cả danh sách (chung với khoá của nhóm).
    pub key: Key,
    /// Chữ chính.
    pub primary: String,
    /// Chữ phụ, nối ngay sau chữ chính (cỡ `caption`).
    pub secondary: Option<String>,
    /// Huy hiệu trạng thái ở đầu hàng (icon, chữ ngắn tuỳ chọn; trạng thái không bao giờ chỉ là màu).
    pub leading: Option<StatusBadge>,
    /// Chữ ở mép phải của hàng.
    pub trailing: Option<String>,
    /// Mục đang được chọn (do app giữ).
    pub selected: bool,
    /// Phát khi người dùng chọn mục (nhấp, Space; Enter nếu không có `on_activate`).
    pub on_select: Msg,
    /// Phát khi người dùng kích hoạt mục (nhấp đúp, Enter). Không có thì dùng `on_select`.
    pub on_activate: Option<Msg>,
    /// Thông điệp khi xin menu ngữ cảnh trên hàng; rỗng khi hàng đã vào cây (`widgets::list::entry` chuyển nó sang phần tử).
    pub on_context_menu: Option<Callback<Point, Msg>>,
}

impl<Msg> ListItem<Msg> {
    /// Experimental: Mục `key` với chữ chính `primary`, phát `on_select` khi được chọn.
    pub fn new(key: impl Into<Key>, primary: impl Into<String>, on_select: Msg) -> Self {
        Self {
            key: key.into(),
            primary: primary.into(),
            secondary: None,
            leading: None,
            trailing: None,
            selected: false,
            on_select,
            on_activate: None,
            on_context_menu: None,
        }
    }

    /// Experimental: Đặt chữ phụ.
    #[must_use]
    pub fn secondary(mut self, text: impl Into<String>) -> Self {
        self.secondary = Some(text.into());
        self
    }

    /// Experimental: Đặt huy hiệu trạng thái ở đầu hàng.
    #[must_use]
    pub fn leading(mut self, badge: StatusBadge) -> Self {
        self.leading = Some(badge);
        self
    }

    /// Experimental: Đặt chữ ở mép phải.
    #[must_use]
    pub fn trailing(mut self, text: impl Into<String>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    /// Experimental: Đặt mục đang được chọn.
    #[must_use]
    pub fn selected(mut self, yes: bool) -> Self {
        self.selected = yes;
        self
    }

    /// Experimental: Đặt thông điệp kích hoạt (nhấp đúp, Enter).
    #[must_use]
    pub fn on_activate(mut self, msg: Msg) -> Self {
        self.on_activate = Some(msg);
        self
    }

    /// Experimental: Đặt thông điệp khi xin menu ngữ cảnh trên hàng (nút phụ, phím ContextMenu, Shift+F10); quy tắc ở
    /// [`Element::on_context_menu`](crate::components::Element::on_context_menu). Hàng không được chọn theo: app tự chọn nếu
    /// muốn.
    #[must_use]
    pub fn on_context_menu(mut self, f: impl Fn(Point) -> Msg + Send + Sync + 'static) -> Self {
        self.on_context_menu = Some(Callback::new(f));
        self
    }
}

/// Experimental: Hàng tiêu đề của một nhóm (nội bộ của [`ElementKind::ListEntry`](crate::components::ElementKind::ListEntry); dựng bằng [`Element::list`](crate::components::Element::list)).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ListHeader<Msg> {
    /// Khoá của nhóm (cũng là khoá của hàng).
    pub key: Key,
    /// Tên nhóm.
    pub title: String,
    /// Nhóm đang thu (chevron ▸).
    pub collapsed: bool,
    /// Phát khi thu/mở.
    pub on_toggle: Option<Msg>,
}

impl<Msg> ListHeader<Msg> {
    /// Experimental: Tiêu đề `title` của nhóm `key`, đang mở và người dùng không thu/mở được. Dùng cho
    /// [`VirtualRow::Header`](crate::widgets::virtual_list::VirtualRow::Header); `Element::list` tự dựng tiêu đề từ `ListSection`.
    pub fn new(key: impl Into<Key>, title: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            title: title.into(),
            collapsed: false,
            on_toggle: None,
        }
    }

    /// Experimental: Đặt nhóm đang thu.
    #[must_use]
    pub fn collapsed(mut self, yes: bool) -> Self {
        self.collapsed = yes;
        self
    }

    /// Experimental: Đặt thông điệp thu/mở nhóm (không mang giá trị: app tự đảo `collapsed`).
    #[must_use]
    pub fn on_toggle(mut self, msg: Msg) -> Self {
        self.on_toggle = Some(msg);
        self
    }
}

/// Experimental: Một hàng của node `list` (dựng bằng [`Element::list`](crate::components::Element::list); ngoài danh sách nó vẫn vẽ và nhận nhấp, nhưng
/// không có mục hoạt động và bàn phím).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ListEntry<Msg> {
    /// Tiêu đề nhóm.
    Header(ListHeader<Msg>),
    /// Mục.
    Item {
        /// Mục.
        item: ListItem<Msg>,
        /// Mục thuộc nhóm có tiêu đề (thụt vào; ← thu nhóm của nó).
        grouped: bool,
    },
    /// Hàng nhiều ô (U-TABLE).
    Cells(TableRow<Msg>),
    /// Experimental: Mục của menu (U-POPUP); dựng bằng [`Element::menu`](crate::components::Element::menu). Có bề rộng tự nhiên
    /// theo nhãn, khác các hàng trên.
    Menu(MenuItem<Msg>),
    /// Experimental: Đường ngăn của menu (U-POPUP), chỉ có khoá: không chọn được, thấp hơn các hàng khác.
    Separator(Key),
}

impl<Msg> ListEntry<Msg> {
    /// Experimental: Khoá của hàng.
    pub fn key(&self) -> &Key {
        match self {
            Self::Header(header) => &header.key,
            Self::Item { item, .. } => &item.key,
            Self::Cells(row) => &row.key,
            Self::Menu(item) => &item.key,
            Self::Separator(key) => key,
        }
    }
}
