//! [`RadioGroup`], [`RadioSpec`], [`Radio`]: mô tả của nhóm chọn một, dữ liệu của `ElementKind::RadioGroup` và
//! `ElementKind::Radio`. Đường dẫn công khai là `macon_ui::widgets::radio::..`; phần vẽ và hợp đồng với app ở đó.

use crate::callback::Callback;
use crate::engine::input::{Key, NamedKey};

/// Tag of `ElementKind::RadioGroup`.
pub(crate) const GROUP_TAG: &str = "radio_group";

/// Tag of `ElementKind::Radio`.
pub(crate) const RADIO_TAG: &str = "radio";

/// Experimental: Exactly-one-choice group; pass it to
/// [`Element::radio_group`](crate::components::Element::radio_group).
#[derive(Debug, Clone, PartialEq)]
pub struct RadioGroup<Msg> {
    pub(crate) options: Vec<String>,
    pub(crate) selected: Option<usize>,
    pub(crate) on_select: Callback<usize, Msg>,
}

impl<Msg> RadioGroup<Msg> {
    /// Experimental: Items labeled `options`; `selected` is the index of the selected item (`None`, or an index out of
    /// range: nothing selected). `on_select` receives the index of the item the user just picked, only when it differs
    /// from `selected`.
    #[must_use]
    pub fn new(
        options: impl IntoIterator<Item = impl Into<String>>,
        selected: Option<usize>,
        on_select: impl Fn(usize) -> Msg + Send + Sync + 'static,
    ) -> Self {
        let options: Vec<String> = options.into_iter().map(Into::into).collect();
        Self {
            selected: selected.filter(|&i| i < options.len()),
            options,
            on_select: Callback::new(on_select),
        }
    }

    /// Experimental: Item labels, in order.
    #[must_use]
    pub fn options(&self) -> &[String] {
        &self.options
    }

    /// Experimental: Index of the selected item.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }
}

/// Experimental: Data of [`ElementKind::RadioGroup`](crate::components::ElementKind::RadioGroup), built by
/// [`Element::radio_group`](crate::components::Element::radio_group).
#[derive(Debug, Clone, PartialEq)]
pub struct RadioSpec<Msg> {
    /// Số mục.
    pub(crate) count: usize,
    pub(crate) selected: Option<usize>,
    pub(crate) on_select: Callback<usize, Msg>,
}

/// Experimental: One item of the group: data of [`ElementKind::Radio`](crate::components::ElementKind::Radio), built by
/// [`Element::radio_group`](crate::components::Element::radio_group).
#[derive(Debug, Clone, PartialEq)]
pub struct Radio {
    pub(crate) label: String,
    pub(crate) selected: bool,
}

/// Việc một phím làm trong nhóm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RadioKey {
    /// ↑/←: mục trước, quay vòng.
    Previous,
    /// ↓/→: mục sau, quay vòng.
    Next,
    /// Space: chọn mục hiện tại.
    Check,
}

impl RadioKey {
    pub(crate) fn of(key: &Key) -> Option<Self> {
        match key {
            Key::Named(NamedKey::ArrowUp | NamedKey::ArrowLeft) => Some(Self::Previous),
            Key::Named(NamedKey::ArrowDown | NamedKey::ArrowRight) => Some(Self::Next),
            Key::Named(NamedKey::Space) => Some(Self::Check),
            _ => None,
        }
    }
}

impl<Msg> RadioSpec<Msg> {
    /// Mục hiện tại: mục mà vòng focus bao và phím tính từ đó. Mục đang chọn, chưa có thì mục đầu.
    pub(crate) fn current(&self) -> usize {
        self.selected.unwrap_or(0)
    }

    /// Mục mà `key` tới khi mục đang chọn là `selected`; `None` với nhóm rỗng.
    pub(crate) fn target(&self, selected: Option<usize>, key: RadioKey) -> Option<usize> {
        let (at, count) = (selected.unwrap_or(0), self.count);
        (count > 0).then(|| match key {
            RadioKey::Previous => (at + count - 1) % count,
            RadioKey::Next => (at + 1) % count,
            RadioKey::Check => at,
        })
    }

    /// Thông điệp khi người dùng chọn mục `at` trong lúc mục đang chọn là `selected`; `None` nếu là chính nó hay không có mục đó.
    pub(crate) fn select(&self, selected: Option<usize>, at: usize) -> Option<Msg> {
        (at < self.count && selected != Some(at)).then(|| self.on_select.call(at))
    }
}
