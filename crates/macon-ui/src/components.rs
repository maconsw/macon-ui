//! Component library: Text, Button, Input, Checkbox, ScrollView...
//! Layout cấp cao dựng trên layout của engine (Split, Dock, Responsive...).
//! Typed style API, design tokens (màu, typography, spacing, radius).
//! Theme Light/Dark.
//! Bộ icon.
//!
//! Hiện có (experimental): cây mô tả bất biến [`Element`]. Chưa có layout, vẽ hay xử lý sự kiện.

use crate::id::Key;

/// [experimental] Loại widget cùng dữ liệu mô tả của nó.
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
}

impl<Msg> ElementKind<Msg> {
    /// [experimental] Tên loại ổn định (dùng để biết state cũ có còn hợp lệ cho widget mới không).
    pub fn tag(&self) -> &'static str {
        match self {
            Self::Label { .. } => "label",
            Self::Button { .. } => "button",
            Self::Panel => "panel",
            Self::Row => "row",
            Self::Column => "column",
            Self::Stack => "stack",
            Self::ScrollView => "scroll_view",
        }
    }
}

/// [experimental] Nút của cây mô tả giao diện: bất biến về mặt khái niệm (dựng lại mỗi lần `view`),
/// generic theo thông điệp `Msg` mà widget có thể phát ra.
///
/// Con của mọi loại đều được phép ở tầng này; nghĩa của con đối với `Label`/`Button` do layout (U3) quyết.
#[derive(Debug, Clone, PartialEq)]
pub struct Element<Msg> {
    key: Option<Key>,
    kind: ElementKind<Msg>,
    children: Vec<Element<Msg>>,
}

impl<Msg> Element<Msg> {
    /// [experimental] Tạo phần tử không khóa, không con.
    pub fn new(kind: ElementKind<Msg>) -> Self {
        Self {
            key: None,
            kind,
            children: Vec::new(),
        }
    }

    fn container(kind: ElementKind<Msg>, children: Vec<Self>) -> Self {
        Self {
            children,
            ..Self::new(kind)
        }
    }

    /// [experimental] Nhãn chữ.
    pub fn label(text: impl Into<String>) -> Self {
        Self::new(ElementKind::Label { text: text.into() })
    }

    /// [experimental] Nút bấm phát `on_press` khi được bấm.
    pub fn button(label: impl Into<String>, on_press: Msg) -> Self {
        Self::new(ElementKind::Button {
            label: label.into(),
            on_press: Some(on_press),
        })
    }

    /// [experimental] Khung chứa `children`.
    pub fn panel(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Panel, children)
    }

    /// [experimental] Hàng ngang.
    pub fn row(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Row, children)
    }

    /// [experimental] Cột dọc.
    pub fn column(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Column, children)
    }

    /// [experimental] Chồng lớp.
    pub fn stack(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Stack, children)
    }

    /// [experimental] Vùng cuộn dọc.
    pub fn scroll_view(children: Vec<Self>) -> Self {
        Self::container(ElementKind::ScrollView, children)
    }

    /// [experimental] Đặt khóa tường minh (xem quy tắc ở `crate::runtime`).
    #[must_use]
    pub fn with_key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// [experimental] Thêm một con vào cuối.
    #[must_use]
    pub fn with_child(mut self, child: Self) -> Self {
        self.children.push(child);
        self
    }

    /// [experimental] Khóa tường minh, nếu có.
    pub fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    /// [experimental] Loại và dữ liệu của phần tử.
    pub fn kind(&self) -> &ElementKind<Msg> {
        &self.kind
    }

    /// [experimental] Tên loại ổn định, xem [`ElementKind::tag`].
    pub fn tag(&self) -> &'static str {
        self.kind.tag()
    }

    /// [experimental] Các con theo thứ tự.
    pub fn children(&self) -> &[Self] {
        &self.children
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

    #[test]
    fn constructors_set_kind_and_tag() {
        assert_eq!(Element::<Msg>::label("hi").tag(), "label");
        assert_eq!(Element::button("OK", Msg::Ok).tag(), "button");
        assert_eq!(Element::<Msg>::panel(vec![]).tag(), "panel");
        assert_eq!(Element::<Msg>::row(vec![]).tag(), "row");
        assert_eq!(Element::<Msg>::column(vec![]).tag(), "column");
        assert_eq!(Element::<Msg>::stack(vec![]).tag(), "stack");
        assert_eq!(Element::<Msg>::scroll_view(vec![]).tag(), "scroll_view");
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
