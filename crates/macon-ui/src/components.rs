//! Component library: Text, Button, Input, Checkbox, ScrollView...
//! Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...).
//! Typed style API, design tokens (màu, typography, spacing, radius).
//! Theme Light/Dark.
//! Bộ icon.
//!
//! Hiện có (experimental): cây mô tả bất biến [`Element`] kèm thuộc tính layout ở cấp phần tử. Thuật toán
//! layout và vẽ nằm ở các module khác; xử lý sự kiện chưa triển khai (`dispatch` mới là khung rỗng, U6 điền).

use crate::engine::geometry::Size;
use crate::id::Key;
use crate::layouts::{Align, Insets, Justify, LayoutProps, Length};
use crate::themes::ColorRole;
use crate::widgets::tabs::TabBar;

/// Experimental: Vai trò chữ (chọn kiểu chữ trong `Typography`, xem `Typography::style_for`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum TextRole {
    /// Chú thích.
    Caption,
    /// Nội dung (mặc định).
    #[default]
    Body,
    /// Tiêu đề phần.
    Title,
    /// Tiêu đề lớn.
    Headline,
    /// Chữ đơn cách.
    Mono,
}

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
    /// Thanh tab (U-TABS): phần tử lá; các tab là vùng con do `widgets::tabs::TabStrip` tính.
    TabBar(TabBar<Msg>),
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
            Self::TabBar(_) => "tab_bar",
        }
    }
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

    /// Experimental: Vùng cuộn dọc.
    pub fn scroll_view(children: Vec<Self>) -> Self {
        Self::container(ElementKind::ScrollView, children)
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

    /// Experimental: Đặt vai trò chữ.
    #[must_use]
    pub fn text_role(mut self, r: TextRole) -> Self {
        self.style.text = r;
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

    /// Experimental: Bật/tắt vô hiệu.
    #[must_use]
    pub fn disabled(mut self, yes: bool) -> Self {
        self.style.disabled = yes;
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
        assert_eq!(
            Element::<Msg>::tab_bar(TabBar::new(vec![])).tag(),
            "tab_bar"
        );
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
