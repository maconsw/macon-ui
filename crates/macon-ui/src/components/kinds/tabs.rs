//! [`TabBar`], [`Tab`], [`StatusBadge`]: mô tả của thanh tab, dữ liệu của `ElementKind::TabBar`. Đường dẫn công khai là
//! `macon_ui::widgets::tabs::..`; hình học, hit-test và phím của `TabBar` cài ở đó.

use crate::icons::Icon;
use crate::id::Key as TabKey;
use crate::themes::ColorRole;

/// Bề rộng tối thiểu mặc định của một tab (dp).
pub(crate) const DEFAULT_MIN_WIDTH: f32 = 96.0;
/// Bề rộng tối đa mặc định của một tab (dp).
pub(crate) const DEFAULT_MAX_WIDTH: f32 = 220.0;

/// Experimental: Huy hiệu trạng thái của một tab: hình biểu tượng, chữ ngắn tuỳ chọn và tên văn bản của trạng thái.
///
/// Trạng thái không bao giờ chỉ là màu (WCAG 1.4.1): luôn có icon (app nên chọn các icon trạng thái khác nhau cho
/// các trạng thái khác nhau). `label` là tên văn bản của trạng thái dùng cho khoá/kiểm thử/dự phòng: paint không
/// đọc nó, và macon-ui chưa có tích hợp trợ năng (trình đọc màn hình) nên `label` chưa được công bố cho công nghệ
/// hỗ trợ; spec `UI-TERM-WPS` hiện chưa có WP trợ năng.
/// `color` phải là vai trò đạt tương phản trên `surface`/`surface_variant` (`Success`, `Warning`, `Error`,
/// `Primary`, `OnSurface`, `TextSecondary`).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct StatusBadge {
    /// Hình biểu tượng.
    pub icon: Icon,
    /// Chữ ngắn đi kèm, ví dụ `"!"`.
    pub text: Option<String>,
    /// Màu của icon và chữ.
    pub color: ColorRole,
    /// Tên văn bản của trạng thái (khoá/kiểm thử/dự phòng; chưa được công bố cho trợ năng, xem [`StatusBadge`]).
    pub label: String,
}

impl StatusBadge {
    /// Experimental: Huy hiệu `icon` màu `color` có tên văn bản `label`, chưa có chữ ngắn.
    pub fn new(icon: Icon, color: ColorRole, label: impl Into<String>) -> Self {
        Self {
            icon,
            text: None,
            color,
            label: label.into(),
        }
    }

    /// Experimental: Thêm chữ ngắn đi kèm icon.
    #[must_use]
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }
}

/// Experimental: Một tab. `key` định danh tab ổn định qua các lần `view` (ADR 0017 H6) và là giá trị
/// [`TabBar::selected`] so khớp; các tab của cùng một thanh phải có khoá khác nhau (trùng thì tab đầu thắng).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Tab<Msg> {
    /// Khoá của tab.
    pub key: TabKey,
    /// Nhãn hiển thị.
    pub label: String,
    /// Huy hiệu trạng thái.
    pub status: Option<StatusBadge>,
    /// Thông điệp khi chọn tab.
    pub on_select: Msg,
    /// Thông điệp khi đóng tab; `None` là không đóng được.
    pub on_close: Option<Msg>,
}

impl<Msg> Tab<Msg> {
    /// Experimental: Tab không huy hiệu, không đóng được.
    pub fn new(key: impl Into<TabKey>, label: impl Into<String>, on_select: Msg) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            status: None,
            on_select,
            on_close: None,
        }
    }

    /// Experimental: Đặt huy hiệu trạng thái.
    #[must_use]
    pub fn status(mut self, s: StatusBadge) -> Self {
        self.status = Some(s);
        self
    }

    /// Experimental: Cho phép đóng, phát `on_close`.
    #[must_use]
    pub fn closable(mut self, on_close: Msg) -> Self {
        self.on_close = Some(on_close);
        self
    }
}

/// Experimental: Thanh tab. Dựng bằng [`TabBar::new`] rồi đưa vào [`Element::tab_bar`](crate::components::Element::tab_bar).
#[derive(Debug, Clone, PartialEq)]
pub struct TabBar<Msg> {
    pub(crate) tabs: Vec<Tab<Msg>>,
    pub(crate) selected: Option<TabKey>,
    /// Chỉ số của tab đầu có khoá `selected`, tính **một lần** ở [`TabBar::selected`] (dựng `view` vốn đã
    /// O(số tab)) để vẽ, hit-test và bàn phím đọc O(1).
    pub(crate) selected_index: Option<usize>,
    pub(crate) min_width: f32,
    pub(crate) max_width: f32,
}

impl<Msg> TabBar<Msg> {
    /// Experimental: Thanh có `tabs`, chưa chọn tab nào, bề rộng tab 96 đến 220 dp.
    pub fn new(tabs: Vec<Tab<Msg>>) -> Self {
        Self {
            tabs,
            selected: None,
            selected_index: None,
            min_width: DEFAULT_MIN_WIDTH,
            max_width: DEFAULT_MAX_WIDTH,
        }
    }

    /// Experimental: Chọn tab có khoá `key` (khoá không khớp tab nào thì không tab nào được chọn). Tìm chỉ số
    /// của tab ngay tại đây (O(số tab), một lần mỗi lần dựng); mọi lần đọc sau là O(1).
    #[must_use]
    pub fn selected(mut self, key: impl Into<TabKey>) -> Self {
        let key = key.into();
        self.selected_index = self.tabs.iter().position(|t| t.key == key);
        self.selected = Some(key);
        self
    }

    /// Experimental: Đặt khoảng bề rộng của một tab (dp). Giá trị không hợp lệ (không hữu hạn, không dương)
    /// dùng mặc định; `min` được nâng lên tối thiểu `controls.min_target` và `max` không nhỏ hơn `min` khi
    /// tính hình học.
    #[must_use]
    pub fn tab_width(mut self, min: f32, max: f32) -> Self {
        self.min_width = min;
        self.max_width = max;
        self
    }

    /// Experimental: Các tab theo thứ tự.
    pub fn tabs(&self) -> &[Tab<Msg>] {
        &self.tabs
    }

    /// Experimental: Khoá của tab được chọn, nếu có: `None` khi chưa gọi [`TabBar::selected`] **và** khi khoá đã
    /// chọn không khớp tab nào (cùng điều kiện với [`TabBar::selected_index`]). O(1).
    pub fn selected_key(&self) -> Option<&TabKey> {
        self.selected_index
            .and_then(|i| self.tabs.get(i))
            .map(|t| &t.key)
    }

    /// Experimental: Chỉ số của tab được chọn (tab đầu có khoá khớp), `None` nếu không có. O(1): đã tính ở
    /// [`TabBar::selected`].
    pub fn selected_index(&self) -> Option<usize> {
        self.selected_index
    }
}
