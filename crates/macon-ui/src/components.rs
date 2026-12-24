//! Component library: Text, Button, Input, Checkbox, ScrollView...
//! Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...).
//! Typed style API, design tokens (màu, typography, spacing, radius).
//! Theme Light/Dark.
//! Bộ icon.
//!
//! Hiện có (experimental): cây mô tả bất biến [`Element`] kèm thuộc tính layout ở cấp phần tử. Thuật toán
//! layout và vẽ nằm ở các module khác; xử lý sự kiện nằm ở `dispatch` (U6), cấu hình bằng thuộc tính tương tác
//! ở cấp phần tử ([`InteractionProps`]).

use std::sync::Arc;

use crate::callback::Callback;
use crate::components::kinds::canvas::Canvas;
use crate::components::kinds::checkbox::Checkbox;
use crate::components::kinds::dock::DockParts;
use crate::components::kinds::image::Image;
use crate::components::kinds::list::ListEntry;
use crate::components::kinds::modal::Placement;
use crate::components::kinds::popup::Anchor;
use crate::components::kinds::progress::ProgressBar;
use crate::components::kinds::radio::{Radio, RadioSpec};
use crate::components::kinds::slider::Slider;
use crate::components::kinds::split::{SplitAxis, SplitSpec};
use crate::components::kinds::switch::Switch;
use crate::components::kinds::tabs::TabBar;
use crate::components::kinds::text_area::TextArea;
use crate::components::kinds::text_input::TextInput;
use crate::components::kinds::virtual_list::VirtualList;
use crate::engine::geometry::{Point, Size};
use crate::engine::input::{CursorIcon, Key as InputKey, NamedKey};
use crate::engine::text::{FontStyle, FontWeight, TextStyle};
use crate::id::Key;
use crate::layout_types::{Align, Insets, Justify, LayoutProps, Length};
use crate::themes::{ColorRole, Typography};

pub use crate::themes::roles::TextRole;

pub(crate) mod kinds;

/// Experimental: Vai trò màu nền của một phần tử.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum SurfaceRole {
    /// Không vẽ nền (trong suốt).
    #[default]
    None,
    /// Màu `background`.
    Background,
    /// Màu `surface`.
    Surface,
    /// Màu `surface_variant`.
    SurfaceVariant,
    /// Màu `primary`.
    Primary,
    /// Màu `selection`.
    Selection,
}

/// Experimental: Vai trò viền của một phần tử.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum BorderRole {
    /// Không viền.
    #[default]
    None,
    /// Viền trang trí (`border`, dưới 3:1, không được là tín hiệu duy nhất).
    Decorative,
    /// Viền có nghĩa (`outline`, ≥ 3:1).
    Outline,
}

/// Experimental: Sắc thái của nút.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Tone {
    /// Nút phụ (nền `surface_variant`, chữ `on_surface`).
    #[default]
    Secondary,
    /// Nút chính (nền `primary`, chữ `on_primary`).
    Primary,
    /// Nút nguy hiểm (nền `error`, chữ `on_error`).
    Danger,
    /// Nút không nền, không viền (chữ `primary`).
    Ghost,
}

/// Experimental: Thuộc tính kiểu dáng ở cấp phần tử (đặt bằng builder). Giá trị mặc định của kiểu dáng
/// tuỳ loại: `Element::panel` đặt sẵn `surface = Surface`; nút phụ (`Tone::Secondary`) tự có viền `Outline`
/// khi `border` là `None`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct StyleProps {
    /// Vai trò chữ (kiểu chữ).
    pub text: TextRole,
    /// Độ đậm của chữ; `None` là theo kiểu của vai trò trong theme.
    pub font_weight: Option<FontWeight>,
    /// Kiểu nghiêng của chữ; `None` là theo kiểu của vai trò trong theme.
    pub font_style: Option<FontStyle>,
    /// Màu chữ tường minh; `None` là tự chọn màu "trên" nền gần nhất có vẽ.
    pub color: Option<ColorRole>,
    /// Màu nền (với nút, nền do [`Tone`] quyết nên trường này bị bỏ qua).
    pub surface: SurfaceRole,
    /// Viền.
    pub border: BorderRole,
    /// Bán kính bo góc (dp); `None` là theo theme (Panel: `radius.medium`, Button: `radius.small`, khác: 0).
    pub radius: Option<f32>,
    /// Sắc thái (chỉ nút dùng).
    pub tone: Tone,
    /// Cho phép chữ của nhãn xuống dòng theo bề rộng.
    pub wrap: bool,
    /// Vô hiệu: vẽ mờ đi và không có lớp trạng thái hover/pressed.
    pub disabled: bool,
}

impl StyleProps {
    /// Kiểu chữ của phần tử: kiểu của vai trò [`StyleProps::text`] trong `typography`, đè bằng độ đậm và kiểu nghiêng đã
    /// đặt. Đo (`layouts`), vẽ (`widgets`) và khung ô nhập (`dispatch`) đều dựng kiểu chữ của phần tử ở đây, nên không lệch
    /// nhau; trường mới đổi kiểu chữ thì thêm ở đây và ở nhánh `LAYOUT | PAINT` của `invalidation::classify_style`.
    pub(crate) fn text_style(&self, typography: &Typography) -> TextStyle {
        let mut style = typography.style_for(self.text);
        if let Some(weight) = self.font_weight {
            style = style.with_weight(weight);
        }
        if let Some(slant) = self.font_style {
            style = style.with_style(slant);
        }
        style
    }
}

/// Experimental: Loại widget cùng dữ liệu mô tả của nó.
///
/// Chọn `enum` đóng thay vì `trait Widget` vì: tập widget của Beta là hữu hạn và do crate này sở hữu;
/// `Clone`/`PartialEq`/`Debug` của cây có sẵn qua `derive` (không cần `dyn`, `Any`, hay `box_clone`);
/// các pha layout/paint/dispatch sau này là `match` có kiểm tra đầy đủ nên thiếu cài đặt là lỗi biên dịch.
/// Nếu cần widget do người dùng định nghĩa, thêm một biến thể `Custom` sau. `#[non_exhaustive]` để
/// thêm biến thể không phá API.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ElementKind<Msg> {
    /// Nhãn chữ.
    Label {
        /// Nội dung.
        text: String,
    },
    /// Nút bấm.
    Button {
        /// Chữ trên nút.
        label: String,
        /// Thông điệp phát ra khi bấm (None: nút vô hiệu về mặt hành vi).
        on_press: Option<Msg>,
    },
    /// Khung nền có viền/bo góc chứa con.
    Panel,
    /// Dàn con theo hàng ngang.
    Row,
    /// Dàn con theo cột dọc.
    Column,
    /// Chồng các con lên nhau.
    Stack,
    /// Vùng cuộn dọc chứa con.
    ScrollView,
    /// Experimental: Vùng cuộn ngang chứa con (ui#96); dựng bằng [`Element::scroll_row`].
    ScrollRow,
    /// Lớp phủ bẫy focus (hộp thoại, bảng lệnh); dựng bằng [`Element::modal`], có đúng một con là nội dung.
    Modal {
        /// Thông điệp phát ra khi người dùng bấm lên scrim hoặc nhấn Esc (`None`: không có gì để phát, nhưng
        /// lớp phủ vẫn chặn phần bên dưới).
        on_dismiss: Option<Msg>,
        /// Vị trí của nội dung trong vùng của lớp phủ.
        placement: Placement,
        /// Vẽ nền mờ (`scrim`) phủ vùng của lớp phủ.
        scrim: bool,
        /// Khóa của widget nhận focus khi modal mở (`None`, hoặc không tìm thấy: widget focus được đầu tiên).
        initial_focus: Option<Key>,
    },
    /// Vùng app tự vẽ (xem [`crate::widgets::canvas`]).
    Canvas {
        /// Mô tả canvas (painter, bộ nhận sự kiện...).
        canvas: Canvas<Msg>,
    },
    /// Thanh tab (U-TABS): phần tử lá; các tab là vùng con do `widgets::tabs::TabStrip` tính.
    TabBar(TabBar<Msg>),
    /// Ô nhập văn bản một dòng (U8b, xem [`crate::widgets::text_input`]): phần tử lá.
    TextInput(TextInput<Msg>),
    /// Danh sách có nhóm (U-LIST): vùng chứa xếp các [`ElementKind::ListEntry`] theo cột; dựng bằng
    /// [`Element::list`]. Focus được (một điểm dừng của Tab cho cả danh sách).
    List,
    /// Một hàng của danh sách (U-LIST): tiêu đề nhóm hoặc mục; phần tử lá cao `controls.list_row_height`, dựng bởi
    /// [`Element::list`].
    ListEntry(ListEntry<Msg>),
    /// Ô soạn văn bản nhiều dòng (U-MULTILINE-EDITOR, xem [`crate::widgets::text_area`]): phần tử lá.
    TextArea(TextArea<Msg>),
    /// Danh sách ảo (U-VIRTUAL-LIST, xem [`crate::widgets::virtual_list`]): vùng chứa mà `UiApp` tự dựng các
    /// [`ElementKind::ListEntry`] quanh vùng nhìn; dựng bằng [`Element::virtual_list`].
    VirtualList(VirtualList<Msg>),
    /// Experimental: Các ô ngăn bằng vạch kéo được (U-SPLIT, xem [`crate::widgets::split`]): con lần lượt là ô, vạch, ô...;
    /// dựng bằng [`Element::split_pane`].
    SplitPane(SplitSpec<Msg>),
    /// Experimental: Một vạch của [`ElementKind::SplitPane`], dựng bởi [`Element::split_pane`]. Focus được bằng bàn phím; đặt
    /// ngoài `split_pane` thì không làm gì.
    Splitter(SplitAxis),
    /// Experimental: Ảnh (U-IMAGE, xem [`crate::widgets::image`]): phần tử lá, không focus; dựng bằng [`Element::image`].
    Image(Image),
    /// Experimental: Bảng (U-TABLE, xem [`crate::widgets::table`]): con đầu là tiêu đề (`split_pane`), con sau là vùng cuộn chứa
    /// danh sách hàng; dựng bằng [`Element::table`].
    Table,
    /// Experimental: Ô đánh dấu có nhãn (U-CHECKBOX, xem [`crate::widgets::checkbox`]); dựng bằng [`Element::checkbox`].
    Checkbox(Checkbox<Msg>),
    /// Experimental: Công tắc bật/tắt có nhãn (U-FORMS, xem [`crate::widgets::switch`]); dựng bằng [`Element::switch`].
    Switch(Switch<Msg>),
    /// Experimental: Thanh tiến độ xác định (U-FORMS, xem [`crate::widgets::progress`]): phần tử lá, không nhận input; dựng bằng
    /// [`Element::progress_bar`].
    ProgressBar(ProgressBar),
    /// Experimental: Nhóm chọn đúng một mục (U-FORMS, xem [`crate::widgets::radio`]): vùng chứa xếp các [`ElementKind::Radio`] theo
    /// cột, một điểm dừng của Tab; dựng bằng [`Element::radio_group`].
    RadioGroup(RadioSpec<Msg>),
    /// Experimental: Một mục của [`ElementKind::RadioGroup`], dựng bởi [`Element::radio_group`]. Không focus được; đặt ngoài nhóm
    /// thì không làm gì.
    Radio(Radio),
    /// Experimental: Thanh trượt chọn một số (U-FORMS, xem [`crate::widgets::slider`]): phần tử lá, focus được; dựng bằng
    /// [`Element::slider`].
    Slider(Slider<Msg>),
    /// Experimental: Khung bảng ghép được (U-DOCK, xem [`crate::widgets::dock`]): con là thanh tab, nội dung và vạch của mọi ô,
    /// xếp phẳng theo thứ tự cây; dựng bằng [`Element::dock`].
    Dock(DockParts<Msg>),
    /// Experimental: Lớp phủ neo vào một widget hay một điểm (U-POPUP, xem [`crate::widgets::popup`]); dựng bằng
    /// [`Element::popup`], có đúng một con là nội dung.
    #[non_exhaustive]
    Popup {
        /// Chỗ mà nội dung bám vào.
        anchor: Anchor,
        /// Thông điệp phát ra khi người dùng nhấp ngoài nội dung hoặc nhấn Esc (`None`: không có gì để phát, nhưng lớp phủ
        /// vẫn chặn phần bên dưới).
        on_dismiss: Option<Msg>,
        /// Khóa của widget nhận focus khi popup mở (`None`, hoặc không tìm thấy: widget focus được đầu tiên).
        initial_focus: Option<Key>,
        /// Nội dung không hẹp hơn neo.
        match_width: bool,
    },
}

impl<Msg> ElementKind<Msg> {
    /// Experimental: Tên loại ổn định (dùng để biết state cũ có còn hợp lệ cho widget mới không).
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Label { .. } => "label",
            Self::Button { .. } => "button",
            Self::Panel => "panel",
            Self::Row => "row",
            Self::Column => "column",
            Self::Stack => "stack",
            Self::ScrollView => "scroll_view",
            Self::ScrollRow => "scroll_row",
            Self::Modal { .. } => "modal",
            Self::Canvas { .. } => "canvas",
            Self::TabBar(_) => "tab_bar",
            Self::TextInput(_) => "text_input",
            Self::List => crate::components::kinds::list::LIST_TAG,
            Self::ListEntry(_) => crate::components::kinds::list::ENTRY_TAG,
            Self::TextArea(_) => "text_area",
            Self::VirtualList(_) => crate::components::kinds::virtual_list::VIRTUAL_TAG,
            Self::SplitPane(_) => crate::components::kinds::split::SPLIT_TAG,
            Self::Splitter(_) => crate::components::kinds::split::SPLITTER_TAG,
            Self::Image(_) => "image",
            Self::Table => crate::components::kinds::table::TABLE_TAG,
            Self::Checkbox(_) => "checkbox",
            Self::Switch(_) => "switch",
            Self::ProgressBar(_) => "progress_bar",
            Self::RadioGroup(_) => crate::components::kinds::radio::GROUP_TAG,
            Self::Radio(_) => crate::components::kinds::radio::RADIO_TAG,
            Self::Slider(_) => "slider",
            Self::Dock(_) => crate::components::kinds::dock::DOCK_TAG,
            Self::Popup { .. } => "popup",
        }
    }
}

/// Experimental: Các nhóm phím điều hướng mà một widget **giữ cho mình** khi đang focus, thay vì để UI dùng
/// (ví dụ canvas terminal giữ Tab, Esc và mũi tên cho chương trình chạy trong nó).
///
/// Phím không thuộc nhóm nào (chữ cái, số, Space, F1..F12...) luôn tới widget đang focus; ngoại lệ: ContextMenu và
/// Shift+F10 khi nó hay tổ tiên có [`Element::on_context_menu`] (canvas có bộ nhận sự kiện vẫn nhận trước). Phím tắt cấp app
/// ([`Ui::on_key`](crate::runtime::Ui::on_key)) và hợp phím thoát focus (mặc định `Ctrl+Shift+F6`) luôn chạy
/// TRƯỚC, nên widget giữ mọi phím cũng không nhốt người dùng.
///
/// Struct `#[non_exhaustive]`: dựng bằng [`KeyCapture::NONE`], [`KeyCapture::ALL`] hoặc các `with_*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct KeyCapture {
    /// Tab (kể cả Shift+Tab).
    pub tab: bool,
    /// Escape.
    pub escape: bool,
    /// Bốn phím mũi tên.
    pub arrows: bool,
    /// Enter.
    pub enter: bool,
    /// PageUp và PageDown.
    pub page_keys: bool,
    /// Home và End.
    pub home_end: bool,
}

impl KeyCapture {
    /// Experimental: Không giữ phím nào (mặc định): UI dùng mọi phím điều hướng.
    pub const NONE: Self = Self {
        tab: false,
        escape: false,
        arrows: false,
        enter: false,
        page_keys: false,
        home_end: false,
    };

    /// Experimental: Giữ mọi nhóm phím điều hướng.
    pub const ALL: Self = Self {
        tab: true,
        escape: true,
        arrows: true,
        enter: true,
        page_keys: true,
        home_end: true,
    };

    /// Experimental: Đặt nhóm Tab.
    #[must_use]
    pub const fn with_tab(mut self, yes: bool) -> Self {
        self.tab = yes;
        self
    }

    /// Experimental: Đặt nhóm Escape.
    #[must_use]
    pub const fn with_escape(mut self, yes: bool) -> Self {
        self.escape = yes;
        self
    }

    /// Experimental: Đặt nhóm mũi tên.
    #[must_use]
    pub const fn with_arrows(mut self, yes: bool) -> Self {
        self.arrows = yes;
        self
    }

    /// Experimental: Đặt nhóm Enter.
    #[must_use]
    pub const fn with_enter(mut self, yes: bool) -> Self {
        self.enter = yes;
        self
    }

    /// Experimental: Đặt nhóm PageUp/PageDown.
    #[must_use]
    pub const fn with_page_keys(mut self, yes: bool) -> Self {
        self.page_keys = yes;
        self
    }

    /// Experimental: Đặt nhóm Home/End.
    #[must_use]
    pub const fn with_home_end(mut self, yes: bool) -> Self {
        self.home_end = yes;
        self
    }

    /// Experimental: `key` có thuộc nhóm đang được giữ không (bỏ qua phím bổ trợ: `Shift+Tab` tính là Tab).
    /// Phím không thuộc nhóm điều hướng nào luôn trả `false` (chúng không cần giữ, vì luôn tới widget).
    pub fn holds(&self, key: &InputKey) -> bool {
        let InputKey::Named(named) = key else {
            return false;
        };
        match named {
            NamedKey::Tab => self.tab,
            NamedKey::Escape => self.escape,
            NamedKey::ArrowUp
            | NamedKey::ArrowDown
            | NamedKey::ArrowLeft
            | NamedKey::ArrowRight => self.arrows,
            NamedKey::Enter => self.enter,
            NamedKey::PageUp | NamedKey::PageDown => self.page_keys,
            NamedKey::Home | NamedKey::End => self.home_end,
            _ => false,
        }
    }

    /// Hợp của hai tập nhóm phím: giữ nhóm nào một trong hai giữ (canvas hợp `Canvas::key_capture` với
    /// `Element::key_capture`).
    pub(crate) const fn union(self, other: Self) -> Self {
        Self {
            tab: self.tab || other.tab,
            escape: self.escape || other.escape,
            arrows: self.arrows || other.arrows,
            enter: self.enter || other.enter,
            page_keys: self.page_keys || other.page_keys,
            home_end: self.home_end || other.home_end,
        }
    }

    /// Phím có thuộc nhóm điều hướng (Tab, Escape, mũi tên, Enter, PageUp/Down, Home/End) không, bất kể
    /// widget có giữ hay không.
    pub(crate) fn is_navigation(key: &InputKey) -> bool {
        Self::ALL.holds(key)
    }
}

/// Experimental: Thuộc tính tương tác ở cấp phần tử (đặt bằng [`Element::focusable`],
/// [`Element::key_capture`], [`Element::cursor_icon`]); `dispatch` đọc khi hit-test và định tuyến phím.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct InteractionProps {
    /// `Some` là ý của người dùng; `None` dùng mặc định của loại widget (nút: có thể focus; còn lại: không).
    pub focusable: Option<bool>,
    /// Các nhóm phím widget giữ khi đang focus.
    pub key_capture: KeyCapture,
    /// Hình con trỏ khi rê chuột lên; `None` dùng mặc định của loại widget (nút: bàn tay; còn lại: mũi tên).
    pub cursor: Option<CursorIcon>,
}

/// Experimental: Nút của cây mô tả giao diện: bất biến về mặt khái niệm (dựng lại mỗi lần `view`),
/// generic theo thông điệp `Msg` mà widget có thể phát ra.
///
/// Con của mọi loại đều được phép ở tầng này; nghĩa của con đối với `Label`/`Button` do layout (U3) quyết.
#[derive(Debug, Clone, PartialEq)]
pub struct Element<Msg> {
    key: Option<Key>,
    kind: ElementKind<Msg>,
    children: Vec<Element<Msg>>,
    layout: LayoutProps,
    style: StyleProps,
    /// `padding` đã được gọi tường minh (kể cả với `Insets::ZERO`): chặn padding mặc định của loại widget.
    padding_set: bool,
    interaction: InteractionProps,
    /// Ngoài `InteractionProps` vì kiểu đó không generic theo `Msg` (và là `Copy`).
    on_context_menu: Option<Callback<Point, Msg>>,
    /// Nút: ↓ kích hoạt như Enter (`Select::button`).
    down_activates: bool,
    tooltip: Option<Arc<str>>,
}

impl<Msg> Element<Msg> {
    /// Experimental: Tạo phần tử không khóa, không con.
    pub fn new(kind: ElementKind<Msg>) -> Self {
        Self {
            key: None,
            kind,
            children: Vec::new(),
            layout: LayoutProps::default(),
            style: StyleProps::default(),
            padding_set: false,
            interaction: InteractionProps::default(),
            on_context_menu: None,
            down_activates: false,
            tooltip: None,
        }
    }

    fn container(kind: ElementKind<Msg>, children: Vec<Self>) -> Self {
        Self {
            children,
            ..Self::new(kind)
        }
    }

    /// Experimental: Nhãn chữ.
    pub fn label(text: impl Into<String>) -> Self {
        Self::new(ElementKind::Label { text: text.into() })
    }

    /// Experimental: Nút bấm phát `on_press` khi được bấm.
    pub fn button(label: impl Into<String>, on_press: Msg) -> Self {
        Self::new(ElementKind::Button {
            label: label.into(),
            on_press: Some(on_press),
        })
    }

    /// Experimental: Khung chứa `children`.
    ///
    /// Kiểu dáng mặc định: nền `surface` (đặt `.surface(SurfaceRole::None)` để trong suốt).
    pub fn panel(children: Vec<Self>) -> Self {
        let mut panel = Self::container(ElementKind::Panel, children);
        panel.style.surface = SurfaceRole::Surface;
        panel
    }

    /// Experimental: Hàng ngang.
    pub fn row(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Row, children)
    }

    /// Experimental: Cột dọc.
    pub fn column(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Column, children)
    }

    /// Experimental: Chồng lớp.
    pub fn stack(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Stack, children)
    }

    /// Experimental: Vùng cuộn dọc (U7). Cắt con theo rect của nó và dời chúng theo độ lệch cuộn của widget (state
    /// của runtime, [`UiRuntime::scroll_offset`](crate::runtime::UiRuntime::scroll_offset)), kẹp vào
    /// `[0, nội dung - vùng nhìn]`; có con trượt của thanh cuộn 6 dp khi nội dung dài hơn vùng nhìn **và** con trượt còn ít
    /// nhất một pixel vật lý hành trình trong dải (dải cao chỉ cỡ `controls.min_target` thì không có: chỉ con lăn và phím
    /// cuộn, xem [`ScrollInfo::thumb`](crate::layouts::ScrollInfo::thumb)). **Phải có chiều cao bị ràng
    /// buộc** (`.height(Length::Fixed(..))`, `Fill` trong cha có chiều cao, hoặc `.max_size(..)`): `Hug` thì nó cao
    /// bằng nội dung và không có gì để cuộn.
    ///
    /// Cuộn bằng con lăn/touchpad (đến `ScrollView` trong cùng dưới con trỏ còn cuộn được), kéo thanh cuộn, và khi nó
    /// đang focus bằng PageUp/PageDown/Home/End/mũi tên. Tab tới được mọi widget trong nó, kể cả
    /// widget đang ngoài vùng nhìn, và cuộn widget đó vào. `ScrollView` **không focus được mặc định**: đặt
    /// [`Element::focusable`]`(true)` khi nội dung không có widget focus được (chỉ có chữ) để cuộn được bằng bàn phím. `UiCx::scroll_into_view` cuộn tới một widget theo yêu cầu của app.
    pub fn scroll_view(children: Vec<Self>) -> Self {
        Self::container(ElementKind::ScrollView, children)
    }

    /// Experimental: Vùng cuộn ngang (ui#96): xếp con như [`Element::row`], cắt chúng theo rect của nó và dời chúng sang trái theo
    /// độ lệch cuộn. Mọi điều nói ở [`Element::scroll_view`] đúng cho nó theo trục ngang: thanh cuộn nằm sát mép dưới, **bề rộng**
    /// phải bị ràng buộc, và nó không focus được mặc định. Con `Fill` đầy vùng nhìn nhưng không hẹp hơn bề rộng tự nhiên của nó,
    /// nên một [`Element::table`] đặt trong đây cuộn ngang thay vì co cột khi thiếu chỗ.
    ///
    /// Cuộn bằng con lăn ngang, touchpad, hay Shift cùng con lăn dọc; khi focus thì ←/→, PageUp/PageDown, Home/End.
    ///
    /// **Hai trục:** đặt một `scroll_view` có bề rộng riêng làm con. Một sự kiện touchpad chéo cuộn cả hai, và thanh cuộn dọc của
    /// `scroll_view` luôn đứng trong vùng nhìn của `scroll_row`.
    ///
    /// ```
    /// use macon_ui::components::Element;
    /// use macon_ui::layouts::Length;
    /// let sheet: Element<()> = Element::label("...").width(Length::Fixed(2000.0));
    /// let body = Element::scroll_view(vec![sheet])
    ///     .width(Length::Fixed(2000.0))
    ///     .height(Length::Fill(1.0));
    /// let both = Element::scroll_row(vec![body]).fill();
    /// assert_eq!(both.tag(), "scroll_row");
    /// ```
    pub fn scroll_row(children: Vec<Self>) -> Self {
        Self::container(ElementKind::ScrollRow, children)
    }

    /// Experimental: Đặt khóa tường minh (xem quy tắc ở `crate::runtime`).
    #[must_use]
    pub fn with_key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Experimental: Thêm một con vào cuối.
    #[must_use]
    pub fn with_child(mut self, child: Self) -> Self {
        self.children.push(child);
        self
    }

    /// Experimental: Khóa tường minh, nếu có.
    pub fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    /// Experimental: Loại và dữ liệu của phần tử.
    pub fn kind(&self) -> &ElementKind<Msg> {
        &self.kind
    }

    /// Experimental: Tên loại ổn định, xem [`ElementKind::tag`].
    pub fn tag(&self) -> &'static str {
        self.kind.tag()
    }

    /// Experimental: Các con theo thứ tự.
    pub fn children(&self) -> &[Self] {
        &self.children
    }

    /// Các con, để `UiApp` thay hàng của danh sách ảo (`widgets::virtual_list::fill`).
    pub(crate) fn children_mut(&mut self) -> &mut Vec<Self> {
        &mut self.children
    }

    /// Experimental: Đặt chiều rộng.
    #[must_use]
    pub fn width(mut self, w: Length) -> Self {
        self.layout.width = w;
        self
    }

    /// Experimental: Đặt chiều cao.
    #[must_use]
    pub fn height(mut self, h: Length) -> Self {
        self.layout.height = h;
        self
    }

    /// Experimental: Đặt `Length::Fill(1.0)` cho cả rộng và cao.
    ///
    /// Trên trục chính của cha, phần tử chia chỗ còn lại cùng các anh em `Fill` khác theo trọng số 1; trên
    /// trục phụ, phần tử đầy vùng nội dung của cha (xem [`layout`](crate::layouts::layout)).
    #[must_use]
    pub fn fill(mut self) -> Self {
        self.layout.width = Length::Fill(1.0);
        self.layout.height = Length::Fill(1.0);
        self
    }

    /// Experimental: Đặt khoảng đệm. Gọi hàm này (kể cả với `Insets::ZERO`) thay padding mặc định của
    /// loại widget (`Panel`, `Button`).
    #[must_use]
    pub fn padding(mut self, p: Insets) -> Self {
        self.layout.padding = p;
        self.padding_set = true;
        self
    }

    /// Experimental: Đặt khoảng cách giữa các con (dp).
    #[must_use]
    pub fn gap(mut self, g: f32) -> Self {
        self.layout.gap = g;
        self
    }

    /// Experimental: Căn con theo trục phụ.
    #[must_use]
    pub fn align(mut self, a: Align) -> Self {
        self.layout.align = a;
        self
    }

    /// Experimental: Phân bố con theo trục chính.
    #[must_use]
    pub fn justify(mut self, j: Justify) -> Self {
        self.layout.justify = j;
        self
    }

    /// Experimental: Đặt kích thước tối thiểu (dp).
    #[must_use]
    pub fn min_size(mut self, s: Size) -> Self {
        self.layout.min = s;
        self
    }

    /// Experimental: Đặt kích thước tối đa (dp).
    #[must_use]
    pub fn max_size(mut self, s: Size) -> Self {
        self.layout.max = s;
        self
    }

    /// Padding đã được đặt tường minh bằng [`Element::padding`] (layout dùng để biết khi nào thay padding
    /// mặc định của loại widget).
    pub(crate) fn has_explicit_padding(&self) -> bool {
        self.padding_set
    }

    /// Experimental: Thuộc tính layout đã đặt bằng builder. `padding` ở đây là giá trị đã đặt, **không** gồm
    /// padding mặc định của loại widget (`Panel`, `Button`); vùng nội dung hiệu lực là `LayoutNode::content`.
    pub fn layout_props(&self) -> &LayoutProps {
        &self.layout
    }

    /// Experimental: Cho phép (hoặc cấm) widget nhận focus bàn phím. Mặc định chỉ nút bấm, thanh tab, ô nhập văn bản và canvas có
    /// bộ nhận sự kiện (xem [`Canvas::focusable`](crate::widgets::canvas::Canvas::focusable)) có thể focus; giá trị
    /// đặt ở đây thắng mặc định của canvas. Widget vô hiệu (nút không có thông điệp) không bao giờ nhận focus, bất kể
    /// giá trị này. Nút `modal` ([`Element::modal`]) và `popup` ([`Element::popup`]) cũng không bao giờ nhận focus, kể cả
    /// `.focusable(true)`: chúng là phạm vi focus chứ không phải một điểm dừng; focus đi vào widget trong nội dung (xem
    /// [`Modal`](crate::widgets::modal::Modal)).
    ///
    /// Focus bám theo [`WidgetId`](crate::id::WidgetId): widget focus được nên có `with_key`. Không có khóa,
    /// id là vị trí trong cha, nên chèn một anh em không khóa phía trước làm id trượt và focus âm thầm sang
    /// widget khác cùng loại.
    #[must_use]
    pub fn focusable(mut self, yes: bool) -> Self {
        self.interaction.focusable = Some(yes);
        self
    }

    /// Experimental: Các nhóm phím widget giữ cho mình khi đang focus (xem [`KeyCapture`]).
    #[must_use]
    pub fn key_capture(mut self, k: KeyCapture) -> Self {
        self.interaction.key_capture = k;
        self
    }

    /// Experimental: Hình con trỏ khi rê chuột lên widget. Đặt trên widget bấm được, không đặt trên con của
    /// nó (con có `cursor_icon` riêng thì chính nó là đích của con trỏ).
    #[must_use]
    pub fn cursor_icon(mut self, c: CursorIcon) -> Self {
        self.interaction.cursor = Some(c);
        self
    }

    /// Experimental: Thông điệp khi người dùng xin menu ngữ cảnh trên phần tử: nhấn nút phụ, hoặc phím ContextMenu hay
    /// Shift+F10 khi phần tử (hay hậu duệ của nó) đang focus. `f` nhận một điểm của cửa sổ (dp), đưa thẳng vào
    /// [`Anchor::Point`] của một [`Menu`](crate::widgets::menu::Menu); app mở menu trong `update`.
    ///
    /// Dùng được trên mọi loại phần tử, kể cả nhãn và panel, và không làm phần tử focus được hay thành đích của con trỏ. Hàng
    /// của danh sách và bảng có hàm cùng tên ở [`ListItem`](crate::widgets::list::ListItem::on_context_menu) và
    /// [`TableRow`](crate::widgets::table::TableRow::on_context_menu).
    ///
    /// **Lan:** đi từ phần tử trên cùng dưới con trỏ (hay phần tử đang focus; với danh sách là hàng hoạt động) lên các tổ tiên;
    /// phần tử **trong cùng** có đăng ký và không vô hiệu nhận, các tổ tiên khác không nhận. Không ra ngoài modal hay popup
    /// trên cùng. Không ai đăng ký thì sự kiện đi như trước (`Ui::on_platform_event`).
    ///
    /// - Thông điệp phát ngay lúc **nhấn**; lần nhả tương ứng không tới app. Focus và mục chọn không đổi.
    /// - Đang giữ nút chính (kéo) thì nhấn nút phụ không mở menu.
    /// - Phím: điểm là góc dưới trái phần thấy được của phần tử đang focus (danh sách: của hàng hoạt động).
    /// - [`Canvas`] có `on_event` tự nhận nút phụ và phím như trước: đăng ký trên nó và trên tổ tiên của nó không được gọi.
    #[must_use]
    pub fn on_context_menu(mut self, f: impl Fn(Point) -> Msg + Send + Sync + 'static) -> Self {
        self.on_context_menu = Some(Callback::new(f));
        self
    }

    /// Như [`Element::on_context_menu`], với closure đã bọc (hàng danh sách chuyển đăng ký của nó sang phần tử).
    pub(crate) fn with_context_menu(mut self, f: Option<Callback<Point, Msg>>) -> Self {
        self.on_context_menu = f;
        self
    }

    /// Đăng ký menu ngữ cảnh, nếu có.
    pub(crate) fn context_menu(&self) -> Option<&Callback<Point, Msg>> {
        self.on_context_menu.as_ref()
    }

    /// Nút: ↓ (không kèm Ctrl/Alt/Logo) cũng kích hoạt nó.
    pub(crate) fn activate_on_down(mut self) -> Self {
        self.down_activates = true;
        self
    }

    /// Xem [`Element::activate_on_down`].
    pub(crate) fn down_activates(&self) -> bool {
        self.down_activates
    }

    /// Experimental: Chú thích ngắn hiện cạnh phần tử khi con trỏ dừng trên nó, hoặc khi nó nhận focus bằng Tab. Chuỗi rỗng là
    /// không có. Hành vi và giới hạn ở [`widgets::tooltip`](crate::widgets::tooltip).
    #[must_use]
    pub fn tooltip(mut self, text: impl Into<String>) -> Self {
        let text: String = text.into();
        self.tooltip = (!text.is_empty()).then(|| text.into());
        self
    }

    /// Chữ của chú thích, nếu có.
    pub(crate) fn tooltip_text(&self) -> Option<&Arc<str>> {
        self.tooltip.as_ref()
    }

    /// Experimental: Thuộc tính tương tác hiện có.
    pub fn interaction_props(&self) -> &InteractionProps {
        &self.interaction
    }

    /// Widget vô hiệu: nút không có thông điệp (`on_press: None`) hoặc đã `.disabled(true)` (`StyleProps::disabled`).
    /// Vô hiệu thì không nhận focus, không hover, không bấm được.
    pub(crate) fn is_disabled(&self) -> bool {
        self.style.disabled || matches!(&self.kind, ElementKind::Button { on_press: None, .. })
    }

    /// Có nhận focus bàn phím không (đã tính mặc định theo loại và trạng thái vô hiệu). Nút `modal` và `popup` luôn là
    /// `false`, bất kể [`Element::focusable`]: chúng chỉ là phạm vi focus, không nằm trong thứ tự Tab và không phải đích focus ban
    /// đầu.
    pub(crate) fn is_focusable(&self) -> bool {
        let overlay = matches!(
            self.kind,
            ElementKind::Modal { .. } | ElementKind::Popup { .. }
        );
        if self.is_disabled() || overlay {
            return false;
        }
        self.interaction
            .focusable
            .unwrap_or_else(|| match &self.kind {
                ElementKind::Button { .. }
                | ElementKind::TabBar(_)
                | ElementKind::List
                | ElementKind::TextInput(_)
                | ElementKind::TextArea(_)
                | ElementKind::VirtualList(_)
                | ElementKind::Splitter(_)
                | ElementKind::Checkbox(_)
                | ElementKind::Switch(_)
                | ElementKind::Slider(_) => true,
                // Mặc định của canvas: `Canvas::focusable`, không đặt thì theo có bộ nhận sự kiện hay không.
                ElementKind::Canvas { canvas } => canvas.is_focusable(),
                // Nhóm rỗng không có gì để focus.
                ElementKind::RadioGroup(spec) => spec.count > 0,
                ElementKind::Label { .. }
                | ElementKind::Panel
                | ElementKind::Row
                | ElementKind::Column
                | ElementKind::Stack
                | ElementKind::ScrollView
                | ElementKind::ScrollRow
                | ElementKind::ProgressBar(_)
                | ElementKind::Radio(_)
                | ElementKind::ListEntry(_)
                | ElementKind::SplitPane(_)
                | ElementKind::Image(_)
                | ElementKind::Dock(_)
                | ElementKind::Table
                | ElementKind::Popup { .. }
                | ElementKind::Modal { .. } => false,
            })
    }

    /// Experimental: Đặt vai trò chữ.
    #[must_use]
    pub fn text_role(mut self, r: TextRole) -> Self {
        self.style.text = r;
        self
    }

    /// Experimental: Đặt độ đậm của chữ, thay cho độ đậm của vai trò chữ ([`Element::text_role`]); thứ tự gọi hai hàm
    /// không quan trọng. Đo và vẽ dùng cùng một kiểu chữ, nên cỡ phần tử theo đúng chữ đậm.
    ///
    /// Có tác dụng ở đúng những loại đọc [`Element::text_role`]: nhãn, nút, nhãn của ô đánh dấu và công tắc, chữ và chữ gợi ý của ô nhập
    /// một dòng và nhiều dòng. Loại khác bỏ qua nó, và phần tử con **không** thừa hưởng: đặt trên `column`, `table`, `list`
    /// hay `tab_bar` thì không đổi chữ nào.
    ///
    /// Họ font không có face đậm thì chữ vẽ như thường, không báo lỗi (xem [`FontWeight`]).
    #[must_use]
    pub fn font_weight(mut self, w: FontWeight) -> Self {
        self.style.font_weight = Some(w);
        self
    }

    /// Experimental: Đặt kiểu nghiêng của chữ. Phạm vi tác dụng và cách kết hợp với vai trò chữ như
    /// [`Element::font_weight`]. Họ font không có face nghiêng thì engine xiên face thẳng khi vẽ (xem [`FontStyle`]).
    #[must_use]
    pub fn font_style(mut self, s: FontStyle) -> Self {
        self.style.font_style = Some(s);
        self
    }

    /// Experimental: Đặt màu chữ tường minh (thay cho màu tự chọn theo nền).
    #[must_use]
    pub fn color(mut self, c: ColorRole) -> Self {
        self.style.color = Some(c);
        self
    }

    /// Experimental: Đặt màu nền.
    #[must_use]
    pub fn surface(mut self, s: SurfaceRole) -> Self {
        self.style.surface = s;
        self
    }

    /// Experimental: Đặt viền.
    #[must_use]
    pub fn border(mut self, b: BorderRole) -> Self {
        self.style.border = b;
        self
    }

    /// Experimental: Đặt bán kính bo góc (dp).
    #[must_use]
    pub fn radius(mut self, r: f32) -> Self {
        self.style.radius = Some(r);
        self
    }

    /// Experimental: Đặt sắc thái của nút.
    #[must_use]
    pub fn tone(mut self, t: Tone) -> Self {
        self.style.tone = t;
        self
    }

    /// Experimental: Bật/tắt xuống dòng của chữ.
    #[must_use]
    pub fn wrap(mut self, yes: bool) -> Self {
        self.style.wrap = yes;
        self
    }

    /// Experimental: Bật/tắt vô hiệu. Trên một node `list` (xem [`Element::list`]) nó đặt vô hiệu cho cả các hàng **đang có** của
    /// danh sách (hàng là widget riêng, không thừa hưởng vô hiệu từ cha); hàng thêm sau bằng `with_child` không được đặt.
    /// Trên một node `radio_group` ([`Element::radio_group`]) nó vô hiệu mọi mục theo cùng cách.
    /// Trên một node `split_pane` ([`Element::split_pane`]) nó vô hiệu mọi vạch theo cùng cách, không vô hiệu nội dung các ô.
    /// Trên một node `dock` ([`Element::dock`]) nó vô hiệu mọi thanh tab và vạch, không vô hiệu nội dung các bảng.
    /// Trên một node `table` ([`Element::table`]) nó vô hiệu tiêu đề, các vạch và mọi hàng; thân vẫn cuộn được.
    #[must_use]
    pub fn disabled(mut self, yes: bool) -> Self {
        self.style.disabled = yes;
        for child in &mut self.children {
            match (&self.kind, &child.kind) {
                (ElementKind::List, ElementKind::ListEntry(_))
                | (ElementKind::RadioGroup(_), ElementKind::Radio(_))
                | (ElementKind::SplitPane(_), ElementKind::Splitter(_))
                | (ElementKind::Dock(_), ElementKind::Splitter(_) | ElementKind::TabBar(_)) => {
                    child.style.disabled = yes;
                }
                // Tiêu đề: các ô cùng nhãn của chúng, và các vạch.
                (ElementKind::Table, ElementKind::SplitPane(_)) => {
                    child.style.disabled = yes;
                    for part in &mut child.children {
                        part.style.disabled = yes;
                        for label in &mut part.children {
                            label.style.disabled = yes;
                        }
                    }
                }
                // Danh sách hàng tự chép vô hiệu xuống các hàng nó dựng; vùng cuộn thì không, để còn cuộn được.
                (ElementKind::Table, ElementKind::ScrollView) => {
                    for rows in &mut child.children {
                        rows.style.disabled = yes;
                    }
                }
                _ => {}
            }
        }
        self
    }

    /// Experimental: Thuộc tính kiểu dáng hiện có.
    pub fn style_props(&self) -> &StyleProps {
        &self.style
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::Key;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Ok,
    }

    /// Người gác cho `invalidation::classify`: các trường riêng của `Element` không destructure được từ module
    /// khác. Thêm trường vào `Element` thì test này không biên dịch; khi đó phải quyết trường mới thuộc bit nào
    /// và sửa `classify` (và bảng QĐ-2 trong `invalidation.rs`) trong cùng PR.
    #[test]
    fn every_element_field_is_known_to_classify() {
        let Element {
            key: _,
            kind: _,
            children: _,
            layout: _,
            style: _,
            padding_set: _,
            interaction: _,
            on_context_menu: _,
            down_activates: _,
            tooltip: _,
        } = Element::<Msg>::label("x");
    }

    #[test]
    fn constructors_set_kind_and_tag() {
        assert_eq!(Element::<Msg>::label("hi").tag(), "label");
        assert_eq!(Element::button("OK", Msg::Ok).tag(), "button");
        assert_eq!(Element::<Msg>::panel(vec![]).tag(), "panel");
        assert_eq!(Element::<Msg>::row(vec![]).tag(), "row");
        assert_eq!(Element::<Msg>::column(vec![]).tag(), "column");
        assert_eq!(Element::<Msg>::stack(vec![]).tag(), "stack");
        assert_eq!(Element::<Msg>::scroll_view(vec![]).tag(), "scroll_view");
        assert_eq!(Element::<Msg>::scroll_row(vec![]).tag(), "scroll_row");
        assert_eq!(
            Element::<Msg>::modal(crate::widgets::modal::Modal::new(Element::label("x"))).tag(),
            "modal"
        );
        assert_eq!(
            Element::<Msg>::tab_bar(TabBar::new(vec![])).tag(),
            "tab_bar"
        );
        let input = Element::<Msg>::text_input(TextInput::new("", |_| Msg::Ok));
        assert_eq!(input.tag(), "text_input");
        assert!(input.is_focusable(), "ô nhập focus mặc định");
        assert!(
            !input.disabled(true).is_focusable(),
            "ô vô hiệu không focus"
        );
        let checkbox = Element::checkbox(Checkbox::new("x", true, Msg::Ok));
        assert_eq!(checkbox.tag(), "checkbox");
    }

    #[test]
    fn a_checkbox_is_focusable_unless_disabled() {
        let checkbox = Element::checkbox(Checkbox::new("x", false, Msg::Ok));
        assert!(checkbox.is_focusable());
        assert!(!checkbox.disabled(true).is_focusable());
    }

    #[test]
    fn interaction_defaults_and_builders() {
        let plain = Element::<Msg>::label("a");
        assert_eq!(plain.interaction_props(), &InteractionProps::default());
        assert!(!plain.is_focusable(), "nhãn không focus mặc định");
        assert!(
            Element::button("b", Msg::Ok).is_focusable(),
            "nút focus mặc định"
        );
        let off = Element::button("b", Msg::Ok).focusable(false);
        assert!(!off.is_focusable());
        let on = Element::<Msg>::panel(vec![])
            .focusable(true)
            .key_capture(KeyCapture::ALL)
            .cursor_icon(CursorIcon::Text);
        assert!(on.is_focusable());
        assert_eq!(on.interaction_props().key_capture, KeyCapture::ALL);
        assert_eq!(on.interaction_props().cursor, Some(CursorIcon::Text));
    }

    #[test]
    fn a_modal_element_is_never_focusable_even_when_asked() {
        let m = Element::<Msg>::modal(crate::widgets::modal::Modal::new(Element::label("x")));
        assert!(!m.is_focusable());
        assert!(!m.focusable(true).is_focusable());
    }

    #[test]
    fn a_button_without_a_message_is_disabled_and_never_focusable() {
        let b = Element::<Msg>::new(ElementKind::Button {
            label: "x".into(),
            on_press: None,
        })
        .focusable(true);
        assert!(b.is_disabled());
        assert!(!b.is_focusable());
    }

    #[test]
    fn key_capture_groups() {
        let k = |n| InputKey::Named(n);
        assert_eq!(KeyCapture::default(), KeyCapture::NONE);
        assert!(!KeyCapture::NONE.holds(&k(NamedKey::Tab)));
        for n in [
            NamedKey::Tab,
            NamedKey::Escape,
            NamedKey::ArrowLeft,
            NamedKey::Enter,
            NamedKey::PageDown,
            NamedKey::End,
        ] {
            assert!(KeyCapture::ALL.holds(&k(n)), "{n:?}");
            assert!(KeyCapture::is_navigation(&k(n)));
        }
        let tab_only = KeyCapture::NONE.with_tab(true);
        assert!(tab_only.holds(&k(NamedKey::Tab)));
        assert!(!tab_only.holds(&k(NamedKey::Escape)));
        // Chữ, Space, phím chức năng: không bao giờ là phím điều hướng.
        for key in [
            InputKey::Character("a".into()),
            k(NamedKey::Space),
            k(NamedKey::F6),
            k(NamedKey::Backspace),
            InputKey::Unidentified,
        ] {
            assert!(!KeyCapture::ALL.holds(&key), "{key:?}");
            assert!(!KeyCapture::is_navigation(&key));
        }
    }

    #[test]
    fn button_carries_message_and_label() {
        let b = Element::button("Gửi", Msg::Ok);
        match b.kind() {
            ElementKind::Button { label, on_press } => {
                assert_eq!(label, "Gửi");
                assert_eq!(on_press.as_ref(), Some(&Msg::Ok));
            }
            other => panic!("không phải Button: {other:?}"),
        }
    }

    #[test]
    fn key_is_optional_and_builder_sets_it() {
        let plain = Element::<Msg>::label("a");
        assert_eq!(plain.key(), None);
        let keyed = plain.with_key("a");
        assert_eq!(keyed.key(), Some(&Key::new("a")));
    }

    #[test]
    fn children_keep_order_and_builder_appends() {
        let col = Element::<Msg>::column(vec![Element::label("1"), Element::label("2")])
            .with_child(Element::label("3"));
        let texts: Vec<_> = col
            .children()
            .iter()
            .map(|c| match c.kind() {
                ElementKind::Label { text } => text.as_str(),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(texts, ["1", "2", "3"]);
    }

    #[test]
    fn tree_is_cloneable_and_comparable() {
        let a = Element::row(vec![Element::button("x", Msg::Ok).with_key("k")]);
        let b = a.clone();
        assert_eq!(a, b);
        assert_ne!(a, Element::row(vec![Element::button("x", Msg::Ok)]));
    }
}
