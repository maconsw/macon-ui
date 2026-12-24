//! [`RadioGroup`], [`RadioSpec`], [`Radio`]: mô tả của nhóm chọn một, dữ liệu của `ElementKind::RadioGroup` và
//! `ElementKind::Radio`. Đường dẫn công khai là `macon_ui::widgets::radio::..`; phần vẽ và hợp đồng với app ở đó.

use crate::callback::Callback;
use crate::engine::input::{Key, NamedKey};

/// Tag của `ElementKind::RadioGroup`.
pub(crate) const GROUP_TAG: &str = "radio_group";

/// Tag của `ElementKind::Radio`.
pub(crate) const RADIO_TAG: &str = "radio";

/// Experimental: Nhóm chọn đúng một mục; đưa vào [`Element::radio_group`](crate::components::Element::radio_group).
#[derive(Debug, Clone, PartialEq)]
pub struct RadioGroup<Msg> {
    pub(crate) options: Vec<String>,
    pub(crate) selected: Option<usize>,
    pub(crate) on_select: Callback<usize, Msg>,
}

impl<Msg> RadioGroup<Msg> {
    /// Experimental: Các mục có nhãn `options`; `selected` là chỉ số mục đang chọn (`None`, hay chỉ số ngoài dãy: chưa chọn mục
    /// nào). `on_select` nhận chỉ số mục người dùng vừa chọn, chỉ khi nó khác `selected`.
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

    /// Experimental: Nhãn các mục, theo thứ tự.
    #[must_use]
    pub fn options(&self) -> &[String] {
        &self.options
    }

    /// Experimental: Chỉ số mục đang chọn.
    #[must_use]
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }
}

/// Experimental: Dữ liệu của [`ElementKind::RadioGroup`](crate::components::ElementKind::RadioGroup), dựng bởi
/// [`Element::radio_group`](crate::components::Element::radio_group).
#[derive(Debug, Clone, PartialEq)]
pub struct RadioSpec<Msg> {
    /// Số mục.
    pub(crate) count: usize,
    pub(crate) selected: Option<usize>,
    pub(crate) on_select: Callback<usize, Msg>,
}

/// Experimental: Một mục của nhóm: dữ liệu của [`ElementKind::Radio`](crate::components::ElementKind::Radio), dựng bởi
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
