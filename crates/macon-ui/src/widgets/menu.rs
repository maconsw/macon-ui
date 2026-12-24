//! `Menu`: danh sách lệnh trong một lớp phủ neo. U-POPUP.
//!
//! # Cấu trúc
//! [`Element::menu`] dựng một [`Popup`] có nội dung là các widget sẵn có, nên app đặt nó như popup (con **cuối** của `Stack`
//! gốc, có trong `view` là đang mở) và không có trạng thái nào phải giữ ngoài đang mở hay không:
//!
//! ```text
//! popup
//! └─ scroll_view @macon.menu.scroll    menu cao hơn cửa sổ thì cuộn
//!    └─ list @macon.menu.items         một điểm dừng của Tab, giữ mục hoạt động
//!       ├─ list_entry @<khoá mục>              cao controls.list_row_height
//!       └─ list_entry @macon.menu.separator.<n>   đường ngăn (n đếm từ 0)
//! ```
//!
//! Khoá của mục phải duy nhất trong menu: trùng khoá là lỗi `reconcile` như giữa mọi anh em. Khoá bắt đầu bằng `macon.` là của
//! macon-ui.
//!
//! # Bàn phím và chuột
//! Do `list` xử lý (`widgets::list`):
//! - ↑/↓ dời mục hoạt động, Home/End về mục đầu/cuối; **bỏ qua** mục vô hiệu và đường ngăn, không quay vòng;
//! - gõ một chữ dời tới mục chọn được kế tiếp có nhãn bắt đầu bằng chữ đó, quay vòng, không phân biệt hoa thường. Mỗi lần chỉ một
//!   chữ (gõ liền nhiều chữ không ghép thành từ), và dấu tiếng Việt phải khớp (`d` không tới "Đóng");
//! - Enter, Space hay nhấp phát [`MenuItem::on_select`] của mục. Menu không tự đóng và không phát kèm thông điệp đóng: app đóng
//!   nó trong `update` của thông điệp đó;
//! - Esc hay nhấp ngoài phát `on_dismiss`; nhấp mục vô hiệu hay đường ngăn không làm gì.
//!
//! Mở ra thì menu nhận focus; mục hoạt động là mục `selected` chọn được đầu tiên, không có thì mục chọn được đầu tiên, và được
//! cuộn vào khung.
//!
//! # Vẽ
//! Mục `selected` có nền `selection` và vạch trái 2 dp như danh sách; mục vô hiệu vẽ mờ. Nhãn một dòng; menu hẹp hơn nhãn (chỉ
//! khi cửa sổ hẹp hơn nhãn) thì nhãn bị cắt ở mép hàng.

use crate::components::kinds::list::ListEntry;
use crate::components::{Element, ElementKind};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::id::Key;
use crate::layouts::{Insets, Length};
use crate::painter::{NodeCtx, Painter, has_area};
use crate::widgets::list;
use crate::widgets::popup::{Anchor, Popup};

pub use crate::components::kinds::menu::MenuItem;

/// Experimental: Mô tả một menu; dựng bằng builder rồi đưa vào [`Element::menu`]. Hành vi ở tài liệu module.
#[derive(Debug, Clone, PartialEq)]
pub struct Menu<Msg> {
    anchor: Anchor,
    on_dismiss: Msg,
    entries: Vec<ListEntry<Msg>>,
    separators: usize,
    match_width: bool,
}

impl<Msg> Menu<Msg> {
    /// Experimental: Menu rỗng cạnh `anchor`; `on_dismiss` phát ra khi người dùng nhấp ngoài hoặc nhấn Esc.
    pub fn new(anchor: Anchor, on_dismiss: Msg) -> Self {
        Self {
            anchor,
            on_dismiss,
            entries: Vec::new(),
            separators: 0,
            match_width: false,
        }
    }

    /// Experimental: Thêm một mục vào cuối.
    #[must_use]
    pub fn item(mut self, item: MenuItem<Msg>) -> Self {
        self.entries.push(ListEntry::Menu(item));
        self
    }

    /// Experimental: Thêm một đường ngăn vào cuối.
    #[must_use]
    pub fn separator(mut self) -> Self {
        let key = Key::new(format!("macon.menu.separator.{}", self.separators));
        self.separators += 1;
        self.entries.push(ListEntry::Separator(key));
        self
    }

    /// Experimental: Menu không hẹp hơn neo (mặc định tắt; xem [`Popup::match_width`]).
    #[must_use]
    pub fn match_width(mut self, yes: bool) -> Self {
        self.match_width = yes;
        self
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Menu neo (xem [`Menu`] và tài liệu của module `widgets::menu`). Đặt làm con **cuối** của `Stack` gốc.
    pub fn menu(menu: Menu<Msg>) -> Self {
        let Menu {
            anchor,
            on_dismiss,
            entries,
            separators: _,
            match_width,
        } = menu;
        let mut items = Self::new(ElementKind::List).width(Length::Fill(1.0));
        for entry in entries {
            let enabled = matches!(&entry, ListEntry::Menu(item) if item.enabled);
            items = items.with_child(list::entry(entry).disabled(!enabled));
        }
        let content = Self::scroll_view(vec![items.with_key("macon.menu.items")])
            .padding(Insets::all(PADDING))
            .with_key("macon.menu.scroll");
        Self::popup(
            Popup::new(anchor, content)
                .on_dismiss(on_dismiss)
                .match_width(match_width),
        )
    }
}

/// Đệm quanh các mục (dp): giữ nền của mục đầu và cuối trong góc bo của khung.
const PADDING: f32 = 4.0;

/// Vẽ một mục: nền như hàng danh sách, rồi nhãn sát trái vùng nội dung.
pub(crate) fn paint_item<Msg>(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, item: &MenuItem<Msg>) {
    let rect = ctx.node.rect;
    if !has_area(rect) {
        return;
    }
    painter.set_clip(ctx.node.clip);
    list::paint_row_surface(painter, ctx, item.selected.then(|| list::bar_rect(rect)));
    let theme = painter.theme;
    let content = ctx.node.content;
    // Hộp chữ = `measured` trừ padding, như nút.
    let height = ctx.node.measured.height - ctx.padding.top - ctx.padding.bottom;
    let origin = Point::new(
        painter.snap(content.origin.x),
        painter.snap(content.origin.y + ((content.size.height - height) / 2.0).max(0.0)),
    );
    let color = painter.fade(theme.colors.on_surface, ctx.style.disabled);
    let style = theme.typography.style_for(ctx.style.text);
    let text = TextPrimitive::new(origin, &item.label, color, style);
    list::text_run(painter, ctx.node.clip, rect, rect, text);
}

/// Vẽ đường ngăn giữa hàng. Là trang trí nên không mờ theo cờ vô hiệu mà mọi đường ngăn đều mang.
pub(crate) fn paint_separator(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>) {
    let rect = ctx.node.rect;
    let width = painter.theme.controls.outline_width;
    let y = painter.snap(rect.origin.y + (rect.size.height - width) / 2.0);
    let line = Rect::new(
        Point::new(rect.origin.x, y),
        Size::new(rect.size.width, width),
    );
    if has_area(line) {
        painter.set_clip(ctx.node.clip);
        painter.rect(RectPrimitive::new(line, painter.theme.colors.border));
    }
}
