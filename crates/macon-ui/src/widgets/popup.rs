//! `Popup`: lớp phủ neo vào một widget hay một điểm (nền của menu, ô chọn). U-POPUP.
//!
//! # Cấu trúc
//! Popup là một tầng phủ như [`Modal`](crate::widgets::modal): app giữ trạng thái mở/đóng, có popup trong `view` là đang mở.
//! Đặt nó làm con **cuối** của `Stack` gốc, không đặt cạnh neo: nhờ vậy nó vẽ trên cùng và không bị cha của neo cắt.
//!
//! ```text
//! stack [ form (có nút "file"), popup neo vào "file" khi app đang mở nó ]
//! ```
//!
//! # Đặt chỗ
//! - Vùng cho phép là rect của nút `popup` (đầy `Stack` cha; với `Stack` gốc là cửa sổ). Nội dung không bao giờ lớn hơn vùng
//!   này, kể cả khi nó đặt cỡ `Fixed`; nội dung dài thì đặt trong `scroll_view`.
//! - Nội dung nằm dưới neo, cách `spacing.xs` (neo là điểm: không cách), mép trái trùng mép trái neo. Không đủ chỗ ở dưới thì
//!   lật lên trên; cả hai phía không đủ thì ở phía dưới rồi kẹp vào vùng, có thể đè lên neo. Chiều ngang chỉ kẹp.
//! - Chỗ đặt tính lại ở mỗi lần layout từ rect **đã cuộn** của neo. Neo bị cuộn khuất thì popup nằm sát mép vùng; không có neo
//!   (không còn trong cây, đứng sau popup, điểm không hữu hạn) thì popup ở giữa vùng. Popup không tự đóng: app bỏ neo thì bỏ
//!   luôn popup.
//!
//! # Hành vi
//! Phạm vi focus, trả focus, hit-test và Esc là **cùng một mã** với `Modal` (`dispatch`), nên các quy tắc ở
//! [`widgets::modal`](crate::widgets::modal) áp nguyên:
//! - nhấn rồi nhả ngoài nội dung, hoặc Esc mà widget đang focus không giữ, phát [`Popup::on_dismiss`] của tầng trên cùng. Cú
//!   nhấp đó không tới widget bên dưới, nên nhấp lại nút mở chỉ đóng popup;
//! - Tab đi vòng trong popup; mở thì focus vào [`Popup::initial_focus`] hay widget focus được đầu tiên, đóng thì focus về chỗ
//!   cũ;
//! - popup trong modal, hay popup trên popup, là con đứng sau trong cùng `Stack`; mỗi lần Esc hay nhấp ngoài đóng một tầng.
//!
//! Vẽ: khung quanh nội dung (nền `Surface`, viền `Outline`, bo `radius.medium`, đổi được bằng kiểu dáng đặt trên chính phần tử
//! `popup`), không scrim. Popup không thêm padding cho nội dung.

use crate::components::{Element, ElementKind};
use crate::id::Key;

pub use crate::components::kinds::popup::Anchor;

/// Experimental: Mô tả một lớp phủ neo; dựng bằng builder rồi đưa vào [`Element::popup`]. Hành vi ở tài liệu module.
#[derive(Debug, Clone, PartialEq)]
pub struct Popup<Msg> {
    content: Box<Element<Msg>>,
    anchor: Anchor,
    on_dismiss: Option<Msg>,
    initial_focus: Option<Key>,
    match_width: bool,
}

impl<Msg> Popup<Msg> {
    /// Experimental: Popup hiện `content` cạnh `anchor`; không `on_dismiss`, rộng theo nội dung.
    pub fn new(anchor: Anchor, content: Element<Msg>) -> Self {
        Self {
            content: Box::new(content),
            anchor,
            on_dismiss: None,
            initial_focus: None,
            match_width: false,
        }
    }

    /// Experimental: Thông điệp phát ra khi người dùng nhấp ngoài nội dung hoặc nhấn Esc.
    #[must_use]
    pub fn on_dismiss(mut self, m: Msg) -> Self {
        self.on_dismiss = Some(m);
        self
    }

    /// Experimental: Khoá của widget (trong nội dung) nhận focus khi popup mở; cùng quy tắc tra với
    /// [`Modal::initial_focus`](crate::widgets::modal::Modal::initial_focus).
    #[must_use]
    pub fn initial_focus(mut self, key: impl Into<Key>) -> Self {
        self.initial_focus = Some(key.into());
        self
    }

    /// Experimental: Nội dung không hẹp hơn neo (mặc định tắt). Không có tác dụng khi neo là điểm.
    #[must_use]
    pub fn match_width(mut self, yes: bool) -> Self {
        self.match_width = yes;
        self
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Lớp phủ neo (xem [`Popup`] và tài liệu của module `widgets::popup`). Đặt làm con **cuối** của `Stack`
    /// gốc.
    pub fn popup(p: Popup<Msg>) -> Self {
        let Popup {
            content,
            anchor,
            on_dismiss,
            initial_focus,
            match_width,
        } = p;
        Self::new(ElementKind::Popup {
            anchor,
            on_dismiss,
            initial_focus,
            match_width,
        })
        .with_child(*content)
        .fill()
    }
}
