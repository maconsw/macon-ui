//! `ListView`: danh sách có nhóm và mục chọn (U-LIST), dùng cho thanh bên (spec 7.2) và bảng lệnh.
//!
//! # Mô hình
//!
//! [`Element::list`] dựng **một node `list` có các hàng là con có khoá**, không phải một lá tự vẽ cả danh sách:
//!
//! ```text
//! list                       focus được (một điểm dừng của Tab), giữ trạng thái `active_item`
//! ├─ list_entry @<khoá nhóm>   tiêu đề nhóm (nếu nhóm có `title`): ▾/▸ và tên nhóm
//! ├─ list_entry @<khoá mục>    mục
//! └─ ...                       mọi hàng cao `controls.list_row_height`, rộng bằng danh sách
//! ```
//!
//! Hàng là widget thật (có `WidgetId` theo khoá, ADR 0017 H6), nên **mọi thứ con trỏ** (hit-test, hover, nhấn, capture,
//! đếm nhấp đúp, phạm vi modal, vùng rỗng khi cuộn khỏi khung, kiểm vùng bấm) đi qua đúng một định nghĩa vùng của
//! `InputIndex`; danh sách không tự tính vùng nào. Khoá của nhóm và của mục **chung một không gian** trong một danh sách
//! (chúng là anh em cùng cha): trùng khoá là lỗi `reconcile` như mọi khoá trùng giữa anh em.
//!
//! # Trạng thái: `active_item`
//!
//! Mục **hoạt động** là mục mà bàn phím đang trỏ tới (vòng focus vẽ quanh hàng đó khi danh sách có focus). Nó là
//! `WidgetState::active_item` của node `list` (khoá của hàng; có thể là hàng tiêu đề nhóm), tách khỏi mục **chọn**
//! (`ListItem::selected`, do app giữ và truyền qua `view`). Có **ba đường ghi**, thuộc hai nhóm nguồn, đều qua setter
//! `UiRuntime::set_active_item` (H5): thao tác của người dùng (`dispatch`: nhấn một hàng ở `press`, phím điều hướng ở
//! `list_navigate`) và bước chốt khung `dispatch::settle_active`, làm cho giá trị lưu **luôn trỏ vào một hàng đang có**
//! (`resolve_active`). Vẽ vòng focus và cuộn-vào-khung chỉ **đọc** giá trị đã chốt.
//!
//! `resolve_active` là **định nghĩa duy nhất** của "hàng hoạt động": khoá đã lưu nếu hàng đó còn; không thì mục đang
//! chọn đầu tiên; không thì hàng đầu tiên; danh sách rỗng thì không có.
//!
//! # Bàn phím
//!
//! Khi `list` có focus (`respond`, một hàm thuần; mọi phím đi qua nó, cả lần lặp):
//!
//! | Phím | Việc |
//! |---|---|
//! | ↑ / ↓ | dời mục hoạt động một hàng (không quay vòng; dừng ở đầu/cuối); giữ phím thì lặp |
//! | Home / End | về hàng đầu / cuối; lần lặp không làm gì thêm |
//! | Enter | mục: `on_activate`, không có thì `on_select`; tiêu đề nhóm: `on_toggle` |
//! | Space | mục: `on_select`; tiêu đề nhóm: `on_toggle` |
//! | ← | tiêu đề đang mở: `on_toggle` (thu). Mục trong nhóm có tiêu đề đang mở: hoạt động nhảy lên tiêu đề rồi `on_toggle` (để mục hoạt động không biến mất khi nhóm thu). Nhóm không có `on_toggle`: không làm gì |
//! | → | tiêu đề đang thu: `on_toggle` (mở). Còn lại: không làm gì |
//!
//! Phím có Ctrl/Alt/Logo, PageUp/PageDown và mọi phím khác không được danh sách dùng; vì danh sách có hành vi riêng nên
//! chúng bị nuốt như ở nút (không tới app). Tab/Shift+Tab rời khỏi danh sách (một điểm dừng cho cả danh sách).
//! `on_toggle` là thông điệp **không mang giá trị**: app tự đảo `collapsed`, nên ← chỉ phát khi nhóm đang mở và →
//! chỉ phát khi đang thu (không thì phím bấm lặp lại sẽ đóng rồi mở).
//!
//! # Chuột
//!
//! Nhấn một hàng: danh sách nhận focus, hàng đó thành mục hoạt động (lúc nhấn, như nút lấy focus lúc nhấn) và **không**
//! cuộn (cuộn giữa lúc nhấn và nhả làm hàng dời khỏi dưới con trỏ). Nhả trên chính hàng đó là một cú nhấp (`click`):
//! lần nhấp thứ **lẻ** của chuỗi (500 ms, cùng hàng) chọn (`on_select`) hoặc, với tiêu đề nhóm, `on_toggle`; lần **chẵn**
//! (nhấp đúp) kích hoạt (`on_activate`, không có thì `on_select`; tiêu đề nhóm: không làm gì để nhấp đúp không đóng
//! rồi mở lại nhóm).
//!
//! # Cuộn
//!
//! Dời mục hoạt động bằng phím báo `ScrollIntent::KeyboardFocus(list)` (cùng đường với Tab vào widget): bộ phân xử U7
//! quyết định, và `active_row` là hộp được đưa vào khung (hàng hoạt động, không phải cả danh sách cao hàng nghìn
//! dp). Danh sách **không tự cuộn** ở đâu cả.
//!
//! # Vẽ
//!
//! - Hàng mục: nền `selection` và vạch trái 2 dp `primary` nếu đang chọn; lớp hover/pressed `on_surface`; huy hiệu
//!   (icon + chữ ngắn) ở đầu; chữ chính (`on_surface`), chữ phụ nối ngay sau (cùng một đoạn chữ, thành **span** cỡ
//!   `caption`), chữ cuối hàng (`trailing`) ở mép phải. Mục trong nhóm có tiêu đề thụt vào bằng bề rộng chevron.
//! - Hàng tiêu đề: chevron ▾ (mở) / ▸ (thu) và tên nhóm (`text_secondary`, `caption`).
//! - Vòng focus của hàng hoạt động (khi danh sách có focus và cửa sổ có focus) nằm **bên trong** hàng
//!   (`controls.focus_ring_width`): vòng chỉ chiếm đúng `rect` của hàng, nên khi hàng nằm trọn trong khung (sau cuộn-vào-khung bằng phím, test `random_reference_model_agrees_with_the_widget`) hai cạnh bên không bị clip của `ScrollView` cắt.
//! - Vị trí chữ dùng số đo **danh nghĩa** (0,5 em mỗi ký tự, như tab): paint chưa có số đo chữ thật. Mỗi đoạn chữ cắt theo
//!   vùng của nó (không có "…"). Chữ chính + phụ luôn nối liền nhau (một đoạn); chỉ vị trí bắt đầu của `trailing` và
//!   bề rộng vùng chính dựa vào số đo danh nghĩa.
//! - Danh sách **không ảo hoá** (mọi hàng là node; chỉ hàng giao với clip được vẽ): chi phí mỗi lần dựng khung là O(số
//!   hàng); số đo ở `changes/U-LIST.md`.
//!
//! # Vô hiệu
//!
//! `Element::disabled(true)` trên node `list` đặt vô hiệu cho **mọi hàng** (xem `Element::disabled`): không focus, không
//! hover, không nhấn, vẽ mờ.

use crate::components::{Element, ElementKind, TextRole};
use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::engine::input::{Key as InputKey, Modifiers, NamedKey};
use crate::engine::text::{Span, TextStyle};
use crate::icons::Icon;
use crate::id::Key;
use crate::layouts::{LayoutNode, LayoutTree, Length, intersect};
use crate::paint::{NodeCtx, Painter, has_area, scale_alpha};
use crate::themes::Theme;
use crate::widgets::tabs::{StatusBadge, nominal, paint_icon};

/// Hai khoảng trắng giữa chữ chính và chữ phụ.
const SECONDARY_GAP: &str = "  ";
/// Bề dày vạch trái của hàng được chọn (dp).
const BAR_DP: f32 = 2.0;
/// Phần tối đa của bề rộng hàng mà chữ `trailing` được chiếm.
const TRAILING_SHARE: f32 = 0.4;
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
}

/// Experimental: Một nhóm mục. Nhóm có `title` có hàng tiêu đề (▾/▸) và thụt các mục; nhóm không có `title` không có
/// hàng tiêu đề, **luôn mở** (`collapsed` và `on_toggle` bị bỏ qua: không có chỗ để mở lại).
///
/// Dựng bằng [`ListSection::new`] và `title`, `collapsed`, `on_toggle` (struct `#[non_exhaustive]`).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ListSection<Msg> {
    /// Khoá của nhóm, duy nhất trong cả danh sách (chung với khoá của mục).
    pub key: Key,
    /// Tiêu đề; `None` là không có hàng tiêu đề.
    pub title: Option<String>,
    /// Nhóm đang thu: các mục không có trong cây (chỉ khi có `title`).
    pub collapsed: bool,
    /// Phát khi người dùng thu/mở nhóm (nhấp tiêu đề, Enter/Space trên tiêu đề, ←/→). Thông điệp không mang giá trị:
    /// app tự đảo `collapsed`. `None`: người dùng không thu/mở được nhóm.
    pub on_toggle: Option<Msg>,
    /// Các mục.
    pub items: Vec<ListItem<Msg>>,
}

impl<Msg> ListSection<Msg> {
    /// Experimental: Nhóm `key` gồm `items`, chưa có tiêu đề.
    pub fn new(key: impl Into<Key>, items: Vec<ListItem<Msg>>) -> Self {
        Self {
            key: key.into(),
            title: None,
            collapsed: false,
            on_toggle: None,
            items,
        }
    }

    /// Experimental: Đặt tiêu đề (nhóm có hàng tiêu đề).
    #[must_use]
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }

    /// Experimental: Đặt nhóm đang thu.
    #[must_use]
    pub fn collapsed(mut self, yes: bool) -> Self {
        self.collapsed = yes;
        self
    }

    /// Experimental: Đặt thông điệp thu/mở nhóm.
    #[must_use]
    pub fn on_toggle(mut self, msg: Msg) -> Self {
        self.on_toggle = Some(msg);
        self
    }
}

/// Experimental: Mô tả một danh sách: các nhóm (xem [`Element::list`]).
#[derive(Debug, Clone, PartialEq)]
pub struct ListView<Msg> {
    sections: Vec<ListSection<Msg>>,
}

impl<Msg> ListView<Msg> {
    /// Experimental: Danh sách gồm `sections`, theo thứ tự.
    pub fn new(sections: Vec<ListSection<Msg>>) -> Self {
        Self { sections }
    }

    /// Experimental: Danh sách phẳng: một nhóm không tiêu đề chứa `items`.
    pub fn flat(items: Vec<ListItem<Msg>>) -> Self {
        Self::new(vec![ListSection::new("", items)])
    }

    /// Experimental: Các nhóm.
    pub fn sections(&self) -> &[ListSection<Msg>] {
        &self.sections
    }
}

/// Experimental: Hàng tiêu đề của một nhóm (nội bộ của [`ElementKind::ListEntry`]; dựng bằng [`Element::list`]).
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

/// Experimental: Một hàng của node `list` (dựng bằng [`Element::list`]; ngoài danh sách nó vẫn vẽ và nhận nhấp, nhưng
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
}

impl<Msg> ListEntry<Msg> {
    /// Experimental: Khoá của hàng.
    pub fn key(&self) -> &Key {
        match self {
            Self::Header(header) => &header.key,
            Self::Item { item, .. } => &item.key,
        }
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Danh sách có nhóm và mục chọn (xem [`crate::widgets::list`]). Rộng `Fill(1.0)`, cao bằng
    /// `số hàng × controls.list_row_height`: đặt nó trong một `ScrollView` có chiều cao bị ràng buộc để cuộn. Focus
    /// được (một điểm dừng của Tab cho cả danh sách).
    #[must_use]
    pub fn list(view: ListView<Msg>) -> Self {
        let mut children = Vec::new();
        for section in view.sections {
            let ListSection {
                key,
                title,
                collapsed,
                on_toggle,
                items,
            } = section;
            let grouped = title.is_some();
            if let Some(title) = title {
                children.push(entry(ListEntry::Header(ListHeader {
                    key,
                    title,
                    collapsed,
                    on_toggle,
                })));
            }
            if !(grouped && collapsed) {
                children.extend(
                    items
                        .into_iter()
                        .map(|item| entry(ListEntry::Item { item, grouped })),
                );
            }
        }
        let mut list = Self::new(ElementKind::List).width(Length::Fill(1.0));
        for child in children {
            list = list.with_child(child);
        }
        list
    }
}

/// Phần tử của một hàng: khoá của hàng, rộng bằng danh sách.
fn entry<Msg>(entry: ListEntry<Msg>) -> Element<Msg> {
    let key = entry.key().clone();
    Element::new(ElementKind::ListEntry(entry))
        .with_key(key)
        .width(Length::Fill(1.0))
}

// ---------------------------------------------------------------------------------------------
// Dữ kiện của hàng cho input
// ---------------------------------------------------------------------------------------------

/// Những gì input cần biết về một hàng (không có chữ hiển thị: chỉ mục input dựng lại mỗi khung, nên giữ nhỏ).
#[derive(Debug, Clone)]
pub(crate) struct EntryFacts<Msg> {
    pub key: Key,
    pub kind: FactKind<Msg>,
}

/// Loại hàng và các thông điệp của nó.
#[derive(Debug, Clone)]
pub(crate) enum FactKind<Msg> {
    Header {
        collapsed: bool,
        on_toggle: Option<Msg>,
    },
    Item {
        selected: bool,
        on_select: Msg,
        on_activate: Option<Msg>,
        grouped: bool,
    },
}

impl<Msg: Clone> From<&ListEntry<Msg>> for EntryFacts<Msg> {
    fn from(entry: &ListEntry<Msg>) -> Self {
        match entry {
            ListEntry::Header(header) => Self {
                key: header.key.clone(),
                kind: FactKind::Header {
                    collapsed: header.collapsed,
                    on_toggle: header.on_toggle.clone(),
                },
            },
            ListEntry::Item { item, grouped } => Self {
                key: item.key.clone(),
                kind: FactKind::Item {
                    selected: item.selected,
                    on_select: item.on_select.clone(),
                    on_activate: item.on_activate.clone(),
                    grouped: *grouped,
                },
            },
        }
    }
}

impl<Msg> EntryFacts<Msg> {
    /// Hàng cho `resolve_active`: khoá và cờ đang chọn (tiêu đề nhóm không bao giờ "đang chọn").
    pub(crate) fn candidate(&self) -> Candidate<'_> {
        Candidate {
            key: &self.key,
            selected: matches!(self.kind, FactKind::Item { selected: true, .. }),
        }
    }

    fn is_header(&self) -> bool {
        matches!(self.kind, FactKind::Header { .. })
    }
}

/// Một hàng cho `resolve_active`: khoá và cờ "đang chọn".
#[derive(Debug, Clone, Copy)]
pub(crate) struct Candidate<'a> {
    pub key: &'a Key,
    pub selected: bool,
}

/// **Định nghĩa duy nhất của hàng hoạt động** (xem mục "Trạng thái" ở đầu module): chỉ số của hàng có khoá `stored` nếu
/// còn; không thì mục đang chọn đầu tiên; không thì hàng đầu tiên; danh sách rỗng thì `None`. Là toàn phần và không
/// phụ thuộc hình học.
pub(crate) fn resolve_active(rows: &[Candidate<'_>], stored: Option<&Key>) -> Option<usize> {
    stored
        .and_then(|key| rows.iter().position(|row| row.key == key))
        .or_else(|| rows.iter().position(|row| row.selected))
        .or((!rows.is_empty()).then_some(0))
}

// ---------------------------------------------------------------------------------------------
// Bàn phím và nhấp: hàm thuần
// ---------------------------------------------------------------------------------------------

/// Phím điều hướng của danh sách.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListKey {
    Up,
    Down,
    Home,
    End,
    Enter,
    Space,
    Left,
    Right,
}

impl ListKey {
    /// Phím dời mục hoạt động: những phím mà lần lặp (giữ phím) được làm tiếp.
    pub(crate) fn moves(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Home | Self::End)
    }
}

/// Phím của danh sách: không kèm Ctrl/Alt/Logo (Shift được phép, như `ScrollView`); mọi phím khác không phải của nó.
pub(crate) fn list_key(key: &InputKey, modifiers: &Modifiers) -> Option<ListKey> {
    if modifiers.ctrl || modifiers.alt || modifiers.logo {
        return None;
    }
    let InputKey::Named(named) = key else {
        return None;
    };
    match named {
        NamedKey::ArrowUp => Some(ListKey::Up),
        NamedKey::ArrowDown => Some(ListKey::Down),
        NamedKey::Home => Some(ListKey::Home),
        NamedKey::End => Some(ListKey::End),
        NamedKey::Enter => Some(ListKey::Enter),
        NamedKey::Space => Some(ListKey::Space),
        NamedKey::ArrowLeft => Some(ListKey::Left),
        NamedKey::ArrowRight => Some(ListKey::Right),
        _ => None,
    }
}

/// Kết quả của một phím: hàng hoạt động mới (chỉ số) và thông điệp phát ra.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Outcome<Msg> {
    pub active: usize,
    pub messages: Vec<Msg>,
}

/// Một phím trên danh sách `rows` đang có hàng hoạt động `active` (chỉ số đã qua `resolve_active`). Hàm thuần.
pub(crate) fn respond<Msg: Clone>(
    rows: &[&EntryFacts<Msg>],
    active: usize,
    key: ListKey,
) -> Outcome<Msg> {
    let last = rows.len().saturating_sub(1);
    let active = active.min(last);
    let stay = |messages: Vec<Msg>| Outcome { active, messages };
    let Some(current) = rows.get(active) else {
        return stay(Vec::new());
    };
    match key {
        ListKey::Up => Outcome {
            active: active.saturating_sub(1),
            messages: Vec::new(),
        },
        ListKey::Down => Outcome {
            active: (active + 1).min(last),
            messages: Vec::new(),
        },
        ListKey::Home => Outcome {
            active: 0,
            messages: Vec::new(),
        },
        ListKey::End => Outcome {
            active: last,
            messages: Vec::new(),
        },
        ListKey::Enter => match &current.kind {
            FactKind::Item {
                on_select,
                on_activate,
                ..
            } => stay(vec![on_activate.as_ref().unwrap_or(on_select).clone()]),
            FactKind::Header { on_toggle, .. } => stay(on_toggle.iter().cloned().collect()),
        },
        ListKey::Space => match &current.kind {
            FactKind::Item { on_select, .. } => stay(vec![on_select.clone()]),
            FactKind::Header { on_toggle, .. } => stay(on_toggle.iter().cloned().collect()),
        },
        ListKey::Left => match &current.kind {
            FactKind::Header {
                collapsed: false,
                on_toggle: Some(msg),
            } => stay(vec![msg.clone()]),
            FactKind::Item { grouped: true, .. } => {
                // Tiêu đề của nhóm là hàng gần nhất phía trước (mục trong nhóm có tiêu đề luôn đứng ngay sau nó).
                let header = rows[..active].iter().rposition(|row| row.is_header());
                match header.map(|at| (at, &rows[at].kind)) {
                    Some((
                        at,
                        FactKind::Header {
                            collapsed: false,
                            on_toggle: Some(msg),
                        },
                    )) => Outcome {
                        active: at,
                        messages: vec![msg.clone()],
                    },
                    _ => stay(Vec::new()),
                }
            }
            FactKind::Header { .. } | FactKind::Item { .. } => stay(Vec::new()),
        },
        ListKey::Right => match &current.kind {
            FactKind::Header {
                collapsed: true,
                on_toggle: Some(msg),
            } => stay(vec![msg.clone()]),
            FactKind::Header { .. } | FactKind::Item { .. } => stay(Vec::new()),
        },
    }
}

/// Thông điệp của một cú nhấp (nhả trên chính hàng đã nhấn) là lần nhấp thứ `count` của chuỗi (≥ 1) trên hàng đó:
/// lẻ chọn (tiêu đề: thu/mở), chẵn kích hoạt (tiêu đề: không làm gì).
pub(crate) fn click<Msg: Clone>(facts: &EntryFacts<Msg>, count: u32) -> Vec<Msg> {
    let double = count.max(1).is_multiple_of(2);
    match &facts.kind {
        FactKind::Item {
            on_select,
            on_activate,
            ..
        } => {
            let msg = if double {
                on_activate.as_ref().unwrap_or(on_select)
            } else {
                on_select
            };
            vec![msg.clone()]
        }
        FactKind::Header { on_toggle, .. } if !double => on_toggle.iter().cloned().collect(),
        FactKind::Header { .. } => Vec::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// Hộp của hàng hoạt động
// ---------------------------------------------------------------------------------------------

/// Node layout của hàng hoạt động của `list` (`active` là `WidgetState::active_item` đã chốt). **Một** định nghĩa cho
/// vòng focus ([`crate::paint`]) và cuộn-vào-khung ([`crate::widgets::scroll`]): hai bên cùng dùng hộp này.
pub(crate) fn active_row<'a>(
    layout: &'a LayoutTree,
    list: &LayoutNode,
    active: Option<&Key>,
) -> Option<&'a LayoutNode> {
    if list.tag != LIST_TAG {
        return None;
    }
    let row = layout.get(&list.id.keyed_child(active?.clone()))?;
    (row.tag == ENTRY_TAG).then_some(row)
}

/// Hộp mà vòng focus của hàng hoạt động chiếm: chính `rect` của hàng (vòng vẽ **bên trong** hàng nên clip của `ScrollView`
/// không cắt hai cạnh bên). Định nghĩa duy nhất, dùng cho vẽ (`paint`) và cuộn-vào-khung (`widgets::scroll`).
pub(crate) fn ring_box(row: Rect) -> Rect {
    row
}

// ---------------------------------------------------------------------------------------------
// Vẽ
// ---------------------------------------------------------------------------------------------

/// Hình học của một hàng (dp, đã snap): các ô, tính từ `rect` của hàng.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RowGeometry {
    /// Ô icon (huy hiệu của mục, chevron của tiêu đề).
    pub icon: Option<Rect>,
    /// Gốc chữ ngắn của huy hiệu và vùng cắt của nó.
    pub badge_text: Option<(Point, Rect)>,
    /// Gốc chữ chính (và phụ), và vùng cắt của nó.
    pub main: Option<(Point, Rect)>,
    /// Gốc chữ cuối hàng và vùng cắt của nó.
    pub trailing: Option<(Point, Rect)>,
    /// Vạch trái 2 dp.
    pub bar: Rect,
}

fn positive_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        fallback
    }
}

/// Kiểu chữ chính và kiểu chữ phụ của danh sách.
fn styles(theme: &Theme) -> (TextStyle, TextStyle) {
    (
        theme.typography.style_for(TextRole::Body),
        theme.typography.style_for(TextRole::Caption),
    )
}

impl RowGeometry {
    /// Bố cục **một lần** của hàng: nguồn duy nhất của các vùng icon, chữ huy hiệu, chữ chính (và phụ), chữ cuối hàng
    /// cho vẽ ([`paint_entry`]) và test hình học. Các vùng cắt chữ **không giao nhau** và nằm trong hàng, từ trái sang phải:
    /// `icon | chữ huy hiệu | chữ chính | chữ cuối hàng`. Hàng hẹp: chữ cuối hàng giữ độ rộng của nó (tối đa
    /// [`TRAILING_SHARE`] hàng và không đè lên icon), phần còn lại cắt chữ chính trước, rồi mới chữ huy hiệu. Vùng chữ huy
    /// hiệu kết thúc ở chỗ bắt đầu vùng chữ chính (lấy luôn khoảng hở), không kéo tới mép phải hàng.
    pub(crate) fn compute<Msg>(
        rect: Rect,
        entry: &ListEntry<Msg>,
        theme: &Theme,
        scale: f32,
    ) -> Self {
        let snap = |v: f32| crate::layouts::snap_to_pixel(v, scale);
        let pad = positive_or(theme.spacing.sm, 8.0);
        let gap = positive_or(theme.spacing.xs, 4.0);
        let icon = positive_or(theme.controls.icon_size, 16.0);
        let (body, caption) = styles(theme);
        let top = |height: f32| snap(rect.origin.y + (rect.size.height - height) / 2.0);
        let right = rect.origin.x + rect.size.width - pad;
        let bar = Rect::new(
            rect.origin,
            Size::new(BAR_DP.min(rect.size.width), rect.size.height),
        );
        let icon_rect = |x: f32| Rect::new(Point::new(snap(x), top(icon)), Size::new(icon, icon));
        let mut cursor = rect.origin.x + pad;
        let mut geometry = Self {
            icon: None,
            badge_text: None,
            main: None,
            trailing: None,
            bar,
        };
        match entry {
            ListEntry::Header(header) => {
                geometry.icon = Some(icon_rect(cursor));
                cursor += icon + gap;
                if !header.title.is_empty() {
                    let height = nominal(&header.title, &caption).height;
                    let zone = Rect::new(
                        Point::new(cursor, rect.origin.y),
                        Size::new((right - cursor).max(0.0), rect.size.height),
                    );
                    geometry.main = Some((Point::new(snap(cursor), top(height)), zone));
                }
            }
            ListEntry::Item { item, grouped } => {
                if *grouped {
                    cursor += icon + gap;
                }
                // Chữ cuối hàng trước: nó giữ độ rộng, phần còn lại của hàng chia cho huy hiệu và chữ chính.
                let content_start = cursor
                    + if item.leading.is_some() {
                        icon + gap
                    } else {
                        0.0
                    };
                let mut content_right = right;
                if let Some(text) = item.trailing.as_ref().filter(|t| !t.is_empty()) {
                    let measured = nominal(text, &caption);
                    let width = measured
                        .width
                        .min(rect.size.width * TRAILING_SHARE)
                        .min((right - content_start).max(0.0));
                    if width > 0.0 {
                        let left = right - width;
                        let zone = Rect::new(
                            Point::new(left, rect.origin.y),
                            Size::new(width, rect.size.height),
                        );
                        geometry.trailing =
                            Some((Point::new(snap(left), top(measured.height)), zone));
                        content_right = left - gap;
                    }
                }
                if let Some(badge) = &item.leading {
                    geometry.icon = Some(icon_rect(cursor));
                    cursor += icon + gap;
                    if let Some(text) = &badge.text {
                        let measured = nominal(text, &caption);
                        // Tới chỗ chữ chính bắt đầu (kể cả khoảng hở), không quá phần còn lại của hàng.
                        let zone_right = (cursor + measured.width + gap).min(content_right);
                        let zone = Rect::new(
                            Point::new(cursor, rect.origin.y),
                            Size::new((zone_right - cursor).max(0.0), rect.size.height),
                        );
                        geometry.badge_text =
                            Some((Point::new(snap(cursor), top(measured.height)), zone));
                        cursor += measured.width + gap;
                    }
                }
                if !item.primary.is_empty() || item.secondary.is_some() {
                    let height = nominal(&item.primary, &body).height;
                    let zone = Rect::new(
                        Point::new(cursor, rect.origin.y),
                        Size::new((content_right - cursor).max(0.0), rect.size.height),
                    );
                    geometry.main = Some((Point::new(snap(cursor), top(height)), zone));
                }
            }
        }
        geometry
    }
}

fn clip_to(node_clip: Option<Rect>, region: Rect) -> Rect {
    node_clip.map_or(region, |c| intersect(c, region))
}

/// Vẽ một hàng của danh sách: nền, vạch, icon, chữ.
pub(crate) fn paint_entry<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    entry: &ListEntry<Msg>,
) {
    let rect = ctx.node.rect;
    if !has_area(rect) {
        return;
    }
    let theme = painter.theme;
    let colors = &theme.colors;
    let disabled = ctx.style.disabled;
    let selected = matches!(entry, ListEntry::Item { item, .. } if item.selected);
    let geometry = RowGeometry::compute(rect, entry, theme, painter.scale);
    let node_clip = ctx.node.clip;
    painter.set_clip(node_clip);

    if selected {
        let fill = painter.fade(colors.selection, disabled);
        painter.rect(RectPrimitive::new(rect, fill));
        let bar = painter.fade(colors.primary, disabled);
        painter.rect(RectPrimitive::new(geometry.bar, bar));
    }
    if !disabled {
        let alpha = if ctx.pressed {
            colors.state_layers.pressed
        } else if ctx.hovered {
            colors.state_layers.hover
        } else {
            0.0
        };
        if alpha > 0.0 {
            painter.rect(RectPrimitive::new(
                rect,
                scale_alpha(colors.on_surface, alpha),
            ));
        }
    }

    let (body, caption) = styles(theme);
    let secondary_color = if selected {
        colors.on_surface
    } else {
        colors.text_secondary
    };
    match entry {
        ListEntry::Header(header) => {
            let color = painter.fade(colors.text_secondary, disabled);
            if let Some(icon_rect) = geometry.icon {
                let region = clip_to(node_clip, intersect(rect, icon_rect));
                if has_area(region) {
                    painter.set_clip(Some(region));
                    let icon = if header.collapsed {
                        Icon::ChevronRight
                    } else {
                        Icon::ChevronDown
                    };
                    paint_icon(painter, icon, icon_rect, color);
                }
            }
            if let Some((origin, zone)) = geometry.main {
                text_run(
                    painter,
                    node_clip,
                    rect,
                    zone,
                    TextPrimitive::new(origin, header.title.as_str(), color, caption),
                );
            }
        }
        ListEntry::Item { item, .. } => {
            if let (Some(badge), Some(icon_rect)) = (&item.leading, geometry.icon) {
                // Trên nền `selection` màu trạng thái không đạt 4,5:1 (success trên `selection` sáng: 3,59), nên hàng đang chọn
                // vẽ huy hiệu bằng `on_surface`; trạng thái vẫn có icon riêng và nhãn chữ, không chỉ màu (WCAG 1.4.1).
                let base = if selected {
                    colors.on_surface
                } else {
                    colors.role(badge.color)
                };
                let color = painter.fade(base, disabled);
                let region = clip_to(node_clip, intersect(rect, icon_rect));
                if has_area(region) {
                    painter.set_clip(Some(region));
                    paint_icon(painter, badge.icon, icon_rect, color);
                }
                if let (Some(text), Some((origin, zone))) = (&badge.text, geometry.badge_text) {
                    text_run(
                        painter,
                        node_clip,
                        rect,
                        zone,
                        TextPrimitive::new(origin, text.as_str(), color, caption),
                    );
                }
            }
            if let Some((origin, zone)) = geometry.main {
                let primary = painter.fade(colors.on_surface, disabled);
                let mut text = item.primary.clone();
                let mut spans = Vec::new();
                if let Some(secondary) = item.secondary.as_ref().filter(|s| !s.is_empty()) {
                    text.push_str(SECONDARY_GAP);
                    let start = text.len();
                    text.push_str(secondary);
                    spans.push(
                        Span::new(start..text.len())
                            .with_size(caption.size)
                            .with_color(painter.fade(secondary_color, disabled)),
                    );
                }
                let mut primitive = TextPrimitive::new(origin, text.clone(), primary, body);
                if !spans.is_empty()
                    && let Ok(with) = primitive.clone().with_spans(spans)
                {
                    primitive = with;
                }
                text_run(painter, node_clip, rect, zone, primitive);
            }
            if let (Some(text), Some((origin, zone))) = (&item.trailing, geometry.trailing) {
                let color = painter.fade(secondary_color, disabled);
                text_run(
                    painter,
                    node_clip,
                    rect,
                    zone,
                    TextPrimitive::new(origin, text.as_str(), color, caption),
                );
            }
        }
    }
    painter.set_clip(node_clip);
}

/// Một đoạn chữ cắt theo `zone` ∩ hàng ∩ clip của tổ tiên; vùng rỗng thì không vẽ.
fn text_run(
    painter: &mut Painter<'_>,
    node_clip: Option<Rect>,
    row: Rect,
    zone: Rect,
    text: TextPrimitive,
) {
    let region = clip_to(node_clip, intersect(row, zone));
    if has_area(region) {
        painter.set_clip(Some(region));
        painter.text(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Select(&'static str),
        Activate(&'static str),
        Toggle(&'static str),
    }

    fn item(key: &'static str, grouped: bool, activate: bool) -> EntryFacts<Msg> {
        EntryFacts {
            key: Key::new(key),
            kind: FactKind::Item {
                selected: false,
                on_select: Msg::Select(key),
                on_activate: activate.then_some(Msg::Activate(key)),
                grouped,
            },
        }
    }

    fn header(key: &'static str, collapsed: bool, toggle: bool) -> EntryFacts<Msg> {
        EntryFacts {
            key: Key::new(key),
            kind: FactKind::Header {
                collapsed,
                on_toggle: toggle.then_some(Msg::Toggle(key)),
            },
        }
    }

    fn refs(rows: &[EntryFacts<Msg>]) -> Vec<&EntryFacts<Msg>> {
        rows.iter().collect()
    }

    fn rows() -> Vec<EntryFacts<Msg>> {
        vec![
            header("h", false, true),
            item("a", true, true),
            item("b", true, false),
        ]
    }

    #[test]
    fn resolve_prefers_stored_then_selected_then_first() {
        let (a, b, c) = (Key::new("a"), Key::new("b"), Key::new("c"));
        fn row(key: &Key, selected: bool) -> Candidate<'_> {
            Candidate { key, selected }
        }
        let list = [row(&a, false), row(&b, true), row(&c, true)];
        assert_eq!(resolve_active(&list, Some(&c)), Some(2));
        assert_eq!(resolve_active(&list, Some(&Key::new("zz"))), Some(1));
        assert_eq!(resolve_active(&list, None), Some(1));
        let none_selected = [row(&a, false), row(&b, false)];
        assert_eq!(resolve_active(&none_selected, None), Some(0));
        assert_eq!(resolve_active(&[], Some(&a)), None);
    }

    #[test]
    fn up_down_clamp_at_the_ends_and_home_end_jump() {
        let rows = rows();
        assert_eq!(respond(&refs(&rows), 0, ListKey::Up).active, 0);
        assert_eq!(respond(&refs(&rows), 2, ListKey::Down).active, 2);
        assert_eq!(respond(&refs(&rows), 1, ListKey::Up).active, 0);
        assert_eq!(respond(&refs(&rows), 1, ListKey::Down).active, 2);
        assert_eq!(respond(&refs(&rows), 1, ListKey::Home).active, 0);
        assert_eq!(respond(&refs(&rows), 0, ListKey::End).active, 2);
    }

    #[test]
    fn enter_activates_or_selects_and_space_selects() {
        let rows = rows();
        assert_eq!(
            respond(&refs(&rows), 1, ListKey::Enter).messages,
            vec![Msg::Activate("a")]
        );
        assert_eq!(
            respond(&refs(&rows), 2, ListKey::Enter).messages,
            vec![Msg::Select("b")]
        );
        assert_eq!(
            respond(&refs(&rows), 1, ListKey::Space).messages,
            vec![Msg::Select("a")]
        );
        assert_eq!(
            respond(&refs(&rows), 0, ListKey::Enter).messages,
            vec![Msg::Toggle("h")]
        );
        assert_eq!(
            respond(&refs(&rows), 0, ListKey::Space).messages,
            vec![Msg::Toggle("h")]
        );
    }

    #[test]
    fn left_collapses_and_right_expands_only_when_it_changes_something() {
        let open = rows();
        assert_eq!(
            respond(&refs(&open), 0, ListKey::Left).messages,
            vec![Msg::Toggle("h")]
        );
        assert!(respond(&refs(&open), 0, ListKey::Right).messages.is_empty());
        let from_item = respond(&refs(&open), 2, ListKey::Left);
        assert_eq!(from_item.active, 0, "mục nhảy lên tiêu đề nhóm của nó");
        assert_eq!(from_item.messages, vec![Msg::Toggle("h")]);
        let shut = vec![header("h", true, true)];
        assert_eq!(
            respond(&refs(&shut), 0, ListKey::Right).messages,
            vec![Msg::Toggle("h")]
        );
        assert!(respond(&refs(&shut), 0, ListKey::Left).messages.is_empty());
        let fixed = vec![header("h", false, false), item("a", true, false)];
        assert!(respond(&refs(&fixed), 1, ListKey::Left).messages.is_empty());
        assert_eq!(respond(&refs(&fixed), 1, ListKey::Left).active, 1);
    }

    #[test]
    fn left_on_an_ungrouped_item_never_touches_an_earlier_section() {
        let rows = vec![
            header("h", false, true),
            item("a", true, false),
            item("loose", false, false),
        ];
        let out = respond(&refs(&rows), 2, ListKey::Left);
        assert_eq!(out.active, 2);
        assert!(out.messages.is_empty());
    }

    #[test]
    fn clicks_select_on_odd_counts_and_activate_on_even_counts() {
        let rows = rows();
        assert_eq!(click(&rows[1], 1), vec![Msg::Select("a")]);
        assert_eq!(click(&rows[1], 2), vec![Msg::Activate("a")]);
        assert_eq!(click(&rows[1], 3), vec![Msg::Select("a")]);
        assert_eq!(click(&rows[2], 2), vec![Msg::Select("b")]);
        assert_eq!(click(&rows[0], 1), vec![Msg::Toggle("h")]);
        assert!(click(&rows[0], 2).is_empty());
        assert_eq!(click(&rows[1], 0), vec![Msg::Select("a")]);
    }

    #[test]
    #[allow(clippy::field_reassign_with_default)]
    fn list_key_requires_plain_modifiers() {
        let none = Modifiers::default();
        let mut ctrl = Modifiers::default();
        ctrl.ctrl = true;
        let mut shift = Modifiers::default();
        shift.shift = true;
        let down = InputKey::Named(NamedKey::ArrowDown);
        assert_eq!(list_key(&down, &none), Some(ListKey::Down));
        assert_eq!(list_key(&down, &shift), Some(ListKey::Down));
        assert_eq!(list_key(&down, &ctrl), None);
        assert_eq!(list_key(&InputKey::Named(NamedKey::PageDown), &none), None);
        assert_eq!(list_key(&InputKey::Named(NamedKey::Tab), &none), None);
    }

    // -----------------------------------------------------------------------------------------
    // Hình học hàng (Codex list-r2 #2): các vùng không giao nhau và nằm trong hàng
    // -----------------------------------------------------------------------------------------

    /// PRNG xorshift64* tự viết (hạt cố định).
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 >> 12;
            self.0 ^= self.0 << 25;
            self.0 ^= self.0 >> 27;
            self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
        }

        fn below(&mut self, n: u64) -> u64 {
            self.next() % n
        }

        /// Chuỗi `n` ký tự `x`.
        fn text(&mut self, max: u64) -> String {
            "x".repeat(usize::try_from(self.below(max + 1)).unwrap_or(0))
        }
    }

    fn badge(text: Option<&str>) -> StatusBadge {
        let badge = StatusBadge::new(
            crate::icons::Icon::StatusWorking,
            crate::themes::ColorRole::Success,
            "đang chạy",
        );
        match text {
            Some(text) => badge.text(text),
            None => badge,
        }
    }

    fn entry(
        badge_text: Option<&str>,
        primary: &str,
        secondary: Option<&str>,
        trailing: Option<&str>,
        grouped: bool,
    ) -> ListEntry<Msg> {
        let mut item = ListItem::new("k", primary, Msg::Select("k")).leading(badge(badge_text));
        if let Some(secondary) = secondary {
            item = item.secondary(secondary);
        }
        if let Some(trailing) = trailing {
            item = item.trailing(trailing);
        }
        ListEntry::Item { item, grouped }
    }

    /// Các vùng có diện tích của một hàng, theo tên.
    fn regions(g: &RowGeometry) -> Vec<(&'static str, Rect)> {
        let mut out = Vec::new();
        out.extend(g.icon.map(|r| ("icon", r)));
        out.extend(g.badge_text.map(|(_, z)| ("badge", z)));
        out.extend(g.main.map(|(_, z)| ("main", z)));
        out.extend(g.trailing.map(|(_, z)| ("trailing", z)));
        out.retain(|(_, r)| r.size.width > 0.0 && r.size.height > 0.0);
        out
    }

    fn assert_regions_are_disjoint_and_inside(row: Rect, g: &RowGeometry, what: &str) {
        const EPS: f32 = 1e-3;
        let zones = regions(g);
        for (name, r) in &zones {
            assert!(
                r.origin.x >= row.origin.x - EPS
                    && r.origin.x + r.size.width <= row.origin.x + row.size.width + EPS,
                "{what}: vùng {name} {r:?} ra ngoài hàng {row:?}"
            );
        }
        for (i, (a_name, a)) in zones.iter().enumerate() {
            for (b_name, b) in &zones[i + 1..] {
                let overlap = a.origin.x < b.origin.x + b.size.width - EPS
                    && b.origin.x < a.origin.x + a.size.width - EPS;
                assert!(
                    !overlap,
                    "{what}: vùng {a_name} {a:?} giao vùng {b_name} {b:?}"
                );
            }
        }
    }

    #[test]
    fn a_long_badge_text_and_a_trailing_text_do_not_overlap() {
        let theme = Theme::light();
        let row = Rect::new(Point::new(0.0, 0.0), Size::new(200.0, 28.0));
        let long = "x".repeat(40);
        let entry = entry(Some(&long), "Mục", None, Some("(12)"), true);
        let g = RowGeometry::compute(row, &entry, &theme, 1.0);
        let (_, badge) = g.badge_text.expect("chữ huy hiệu");
        let (_, trailing) = g.trailing.expect("chữ cuối hàng");
        assert!(
            badge.origin.x + badge.size.width <= trailing.origin.x,
            "huy hiệu {badge:?} không được vươn vào chữ cuối hàng {trailing:?}"
        );
        assert_regions_are_disjoint_and_inside(row, &g, "badge dài + trailing");
    }

    #[test]
    fn narrow_rows_cut_the_main_text_before_the_badge_and_keep_the_trailing_text() {
        let theme = Theme::light();
        let caption = theme.typography.style_for(TextRole::Caption);
        let badge_width = nominal("abcdef", &caption).width;
        let trailing_width = nominal("(12)", &caption).width;
        let entry = entry(Some("abcdef"), "Mục rất rất dài", None, Some("(12)"), true);
        let geometry = |width: f32| {
            let row = Rect::new(Point::new(0.0, 0.0), Size::new(width, 28.0));
            RowGeometry::compute(row, &entry, &theme, 1.0)
        };
        let main_width = |g: &RowGeometry| g.main.map_or(0.0, |(_, z)| z.size.width);
        // Thu hẹp dần: chữ chính hết chỗ trước, và đúng lúc đó huy hiệu còn nguyên.
        let width = (100..=300)
            .rev()
            .map(|w| w as f32)
            .find(|w| main_width(&geometry(*w)) <= 0.0)
            .expect("hàng đủ hẹp để cắt hết chữ chính");
        assert!(width > 100.0, "chữ chính phải còn chỗ ở hàng đủ rộng");
        let g = geometry(width);
        let (_, badge) = g.badge_text.expect("chữ huy hiệu");
        assert!(
            badge.size.width >= badge_width,
            "huy hiệu chưa bị cắt: {badge:?}"
        );
        // Hàng hẹp hơn nữa: huy hiệu bị cắt, chữ cuối hàng vẫn nguyên.
        let g = geometry(width - 12.0);
        let (_, badge) = g.badge_text.expect("chữ huy hiệu");
        assert!(badge.size.width < badge_width, "huy hiệu bị cắt: {badge:?}");
        let (_, trailing) = g.trailing.expect("chữ cuối hàng");
        assert!(
            (trailing.size.width - trailing_width).abs() < 1e-3,
            "chữ cuối hàng giữ nguyên"
        );
    }

    /// Mô hình ngẫu nhiên: độ rộng hàng, chữ huy hiệu dài hay ngắn, chữ cuối hàng dài/ngắn/không có, chữ chính/phụ, thụt vào.
    #[test]
    fn random_rows_have_disjoint_regions_inside_the_row() {
        let mut rng = Rng(0xD1B5_4A32_D192_ED03);
        for theme in [Theme::light(), Theme::dark()] {
            let caption = theme.typography.style_for(TextRole::Caption);
            for case in 0..3000 {
                let width = 64.0 + rng.below(337) as f32;
                let row = Rect::new(
                    Point::new(rng.below(30) as f32, 10.0),
                    Size::new(width, 28.0),
                );
                let badge_text = match rng.below(3) {
                    0 => None,
                    1 => Some(rng.text(3)),
                    _ => Some(rng.text(60)),
                };
                let trailing = match rng.below(3) {
                    0 => None,
                    1 => Some(rng.text(4)),
                    _ => Some(rng.text(40)),
                };
                let primary = rng.text(30);
                let secondary = (rng.below(2) == 0).then(|| rng.text(20));
                let grouped = rng.below(2) == 0;
                let entry = entry(
                    badge_text.as_deref(),
                    &primary,
                    secondary.as_deref(),
                    trailing.as_deref(),
                    grouped,
                );
                let g = RowGeometry::compute(row, &entry, &theme, 1.0);
                let what = format!(
                    "ca {case}: rộng {width}, badge {badge_text:?}, trailing {trailing:?}, chính {primary:?}"
                );
                assert_regions_are_disjoint_and_inside(row, &g, &what);
                // Hàng hẹp: huy hiệu chỉ bị cắt khi chữ chính đã hết chỗ.
                if let (Some(text), Some((_, zone))) = (&badge_text, g.badge_text) {
                    let full = nominal(text, &caption).width;
                    if zone.size.width + 1e-3 < full {
                        let main_width = g.main.map_or(0.0, |(_, z)| z.size.width);
                        assert!(
                            main_width <= 1e-3,
                            "{what}: huy hiệu bị cắt khi chữ chính còn chỗ"
                        );
                    }
                }
                // Chữ cuối hàng giữ độ rộng của nó khi hàng đủ rộng (không bị cắt bởi vùng icon).
                if let (Some(text), Some((_, zone))) = (&trailing, g.trailing)
                    && width >= 160.0
                {
                    let want = nominal(text, &caption).width.min(width * TRAILING_SHARE);
                    assert!(
                        (zone.size.width - want).abs() < 1e-3,
                        "{what}: chữ cuối hàng bị cắt"
                    );
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Đo hiệu năng (U-LIST-MEASURE): hình học của 1.000 hàng không đổi
    // -----------------------------------------------------------------------------------------

    /// 1.000 hàng có huy hiệu, chữ chính tiếng Việt, chữ phụ và chữ cuối hàng; bề rộng 120..400 dp.
    fn bench_rows() -> Vec<(Rect, ListEntry<Msg>)> {
        let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
        (0..1000)
            .map(|i| {
                let width = 120.0 + rng.below(281) as f32;
                let row = Rect::new(Point::new(0.0, i as f32 * 28.0), Size::new(width, 28.0));
                let primary = format!("phiên {i}: Tiếng Việt có dấu");
                let trailing = format!("({i})");
                let e = entry(
                    Some("chờ"),
                    &primary,
                    Some("đang chạy"),
                    Some(&trailing),
                    i % 2 == 0,
                );
                (row, e)
            })
            .collect()
    }

    /// Chỉ in số (máy dùng chung), không assert thời gian. Chạy:
    /// `cargo test --release -p macon-ui --lib -- --ignored --nocapture bench_row_geometry`.
    #[test]
    #[ignore = "bench: chạy với --release --ignored --nocapture"]
    fn bench_row_geometry_of_1000_unchanged_rows() {
        let theme = Theme::light();
        let rows = bench_rows();
        let mut samples = Vec::new();
        for _ in 0..300 {
            let t = std::time::Instant::now();
            for (rect, entry) in &rows {
                std::hint::black_box(RowGeometry::compute(*rect, entry, &theme, 1.0));
            }
            samples.push(t.elapsed());
        }
        samples.sort();
        println!(
            "list row geometry, 1000 rows, nominal: p50 {:?} p95 {:?}",
            samples[150], samples[285]
        );
    }
}
