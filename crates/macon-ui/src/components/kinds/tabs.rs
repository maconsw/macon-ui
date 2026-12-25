//! [`TabBar`], [`Tab`], [`StatusBadge`]: mô tả của thanh tab, dữ liệu của `ElementKind::TabBar`. Đường dẫn công khai là
//! `macon_ui::widgets::tabs::..`; hình học, hit-test và phím của `TabBar` cài ở đó.

use crate::icons::Icon;
use crate::id::Key as TabKey;
use crate::themes::ColorRole;

/// Default minimum width of a tab (dp).
pub(crate) const DEFAULT_MIN_WIDTH: f32 = 96.0;
/// Default maximum width of a tab (dp).
pub(crate) const DEFAULT_MAX_WIDTH: f32 = 220.0;

/// Experimental: Status badge of a tab: an icon, optional short text and the text name of the status.
///
/// Status is never color alone (WCAG 1.4.1): there is always an icon (the app should pick different status icons for
/// different statuses). `label` is the text name of the status, for keys/testing/fallback: paint does not read it, and
/// macon-ui has no accessibility (screen reader) integration yet, so `label` is not yet announced to assistive
/// technology; spec `UI-TERM-WPS` currently has no accessibility WP. `color` must be a role that meets contrast on
/// `surface`/`surface_variant` (`Success`, `Warning`, `Error`, `Primary`, `OnSurface`, `TextSecondary`).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct StatusBadge {
    /// Icon.
    pub icon: Icon,
    /// Accompanying short text, for example `"!"`.
    pub text: Option<String>,
    /// Color of the icon and text.
    pub color: ColorRole,
    /// Text name of the status (keys/testing/fallback; not yet announced to accessibility, see [`StatusBadge`]).
    pub label: String,
}

impl StatusBadge {
    /// Experimental: Badge `icon` in color `color` with text name `label`, no short text yet.
    pub fn new(icon: Icon, color: ColorRole, label: impl Into<String>) -> Self {
        Self {
            icon,
            text: None,
            color,
            label: label.into(),
        }
    }

    /// Experimental: Adds short text accompanying the icon.
    #[must_use]
    pub fn text(mut self, text: impl Into<String>) -> Self {
        self.text = Some(text.into());
        self
    }
}

/// Experimental: One tab. `key` identifies the tab stably across `view` runs (ADR 0017 H6) and is the value
/// [`TabBar::selected`] matches against; tabs of the same bar must have different keys (on duplicates the first wins).
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Tab<Msg> {
    /// Key of the tab.
    pub key: TabKey,
    /// Displayed label.
    pub label: String,
    /// Status badge.
    pub status: Option<StatusBadge>,
    /// Message when the tab is selected.
    pub on_select: Msg,
    /// Message when the tab is closed; `None` means it cannot be closed.
    pub on_close: Option<Msg>,
}

impl<Msg> Tab<Msg> {
    /// Experimental: A tab with no badge, not closable.
    pub fn new(key: impl Into<TabKey>, label: impl Into<String>, on_select: Msg) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            status: None,
            on_select,
            on_close: None,
        }
    }

    /// Experimental: Sets the status badge.
    #[must_use]
    pub fn status(mut self, s: StatusBadge) -> Self {
        self.status = Some(s);
        self
    }

    /// Experimental: Allows closing, emits `on_close`.
    #[must_use]
    pub fn closable(mut self, on_close: Msg) -> Self {
        self.on_close = Some(on_close);
        self
    }
}

/// Experimental: Tab bar. Build it with [`TabBar::new`] then pass it to
/// [`Element::tab_bar`](crate::components::Element::tab_bar).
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
    /// Experimental: A bar with `tabs`, no tab selected, tab width 96 to 220 dp.
    pub fn new(tabs: Vec<Tab<Msg>>) -> Self {
        Self {
            tabs,
            selected: None,
            selected_index: None,
            min_width: DEFAULT_MIN_WIDTH,
            max_width: DEFAULT_MAX_WIDTH,
        }
    }

    /// Experimental: Selects the tab with key `key` (if the key matches no tab, no tab is selected). Finds the tab's
    /// index right here (O(number of tabs), once per build); every later read is O(1).
    #[must_use]
    pub fn selected(mut self, key: impl Into<TabKey>) -> Self {
        let key = key.into();
        self.selected_index = self.tabs.iter().position(|t| t.key == key);
        self.selected = Some(key);
        self
    }

    /// Experimental: Sets the width range of a tab (dp). Invalid values (non-finite, non-positive) use the default;
    /// `min` is raised to at least `controls.min_target` and `max` is not smaller than `min` when computing the
    /// geometry.
    #[must_use]
    pub fn tab_width(mut self, min: f32, max: f32) -> Self {
        self.min_width = min;
        self.max_width = max;
        self
    }

    /// Experimental: The tabs in order.
    pub fn tabs(&self) -> &[Tab<Msg>] {
        &self.tabs
    }

    /// Experimental: Key of the selected tab, if any: `None` when [`TabBar::selected`] has not been called **and** when
    /// the selected key matches no tab (same condition as [`TabBar::selected_index`]). O(1).
    pub fn selected_key(&self) -> Option<&TabKey> {
        self.selected_index
            .and_then(|i| self.tabs.get(i))
            .map(|t| &t.key)
    }

    /// Experimental: Index of the selected tab (the first tab with a matching key), `None` if there is none. O(1):
    /// already computed in [`TabBar::selected`].
    pub fn selected_index(&self) -> Option<usize> {
        self.selected_index
    }
}
