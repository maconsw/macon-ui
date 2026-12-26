//! Component library: Text, Button, Input, Checkbox, ScrollView... High-level layouts built on the engine's layout
//! (Split, Dock, Responsive...). Typed style API, design tokens (color, typography, spacing, radius). Light/Dark theme.
//! Icon set.
//!
//! Currently available (experimental): the immutable description tree [`Element`] with element-level layout properties.
//! The layout and paint algorithms live in other modules; event handling is in `dispatch` (U6), configured by
//! element-level interaction properties ([`InteractionProps`]).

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
use crate::components::kinds::rich_text::RichText;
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

pub use crate::themes::roles::{BorderRole, Elevation, SurfaceRole, TextRole};

pub(crate) mod kinds;

/// Experimental: The tone of a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Tone {
    /// Secondary button (`surface_variant` background, `on_surface` text).
    #[default]
    Secondary,
    /// Primary button (`primary` background, `on_primary` text).
    Primary,
    /// Danger button (`error` background, `on_error` text).
    Danger,
    /// Button with no background and no border (`primary` text).
    Ghost,
}

/// Experimental: Element-level style properties (set with builders). The default style depends on the kind:
/// `Element::panel` presets `surface = Surface`; a secondary button (`Tone::Secondary`) gets an `Outline` border by
/// itself when `border` is `None`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[non_exhaustive]
pub struct StyleProps {
    /// Text role (type style).
    pub text: TextRole,
    /// Text weight; `None` follows the style of the role in the theme.
    pub font_weight: Option<FontWeight>,
    /// Text slant; `None` follows the style of the role in the theme.
    pub font_style: Option<FontStyle>,
    /// Explicit text color; `None` picks the "on" color of the nearest painted background.
    pub color: Option<ColorRole>,
    /// Background color (for buttons the background is decided by [`Tone`], so this field is ignored).
    pub surface: SurfaceRole,
    /// Border.
    pub border: BorderRole,
    /// Corner radius (dp); `None` follows the theme (Panel: `radius.medium`, Button: `radius.small`, others: 0).
    pub radius: Option<f32>,
    /// Elevation (see [`Element::elevation`]).
    pub elevation: Elevation,
    /// Tone (used by buttons only).
    pub tone: Tone,
    /// Lets the label text wrap according to the width.
    pub wrap: bool,
    /// Disabled: painted dimmed and with no hover/pressed state layer.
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

/// Experimental: The widget kind together with its description data.
///
/// A closed `enum` was chosen over a `trait Widget` because: the Beta widget set is finite and owned by this crate; the
/// tree gets `Clone`/`PartialEq`/`Debug` from `derive` (no `dyn`, `Any`, or `box_clone` needed); the later
/// layout/paint/dispatch phases are exhaustively checked `match`es, so a missing implementation is a compile error. If
/// user-defined widgets are needed, add a `Custom` variant later. `#[non_exhaustive]` so that adding variants does not
/// break the API.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ElementKind<Msg> {
    /// Text label.
    Label {
        /// Content.
        text: String,
    },
    /// Push button.
    Button {
        /// Text on the button.
        label: String,
        /// Message emitted when pressed (None: the button is behaviorally disabled).
        on_press: Option<Msg>,
    },
    /// Background frame with border/rounded corners that contains children.
    Panel,
    /// Lays out children in a horizontal row.
    Row,
    /// Lays out children in a vertical column.
    Column,
    /// Stacks the children on top of each other.
    Stack,
    /// Vertical scroll area containing children.
    ScrollView,
    /// Experimental: Horizontal scroll area containing children (ui#96); built with [`Element::scroll_row`].
    ScrollRow,
    /// Focus-trapping overlay (dialog, command palette); built with [`Element::modal`], has exactly one child, the
    /// content.
    Modal {
        /// Message emitted when the user clicks the scrim or presses Esc (`None`: there is nothing to emit, but the
        /// overlay still blocks what is underneath).
        on_dismiss: Option<Msg>,
        /// Position of the content within the overlay area.
        placement: Placement,
        /// Paints a dimming background (`scrim`) over the overlay area.
        scrim: bool,
        /// Key of the widget that receives focus when the modal opens (`None`, or not found: the first focusable
        /// widget).
        initial_focus: Option<Key>,
    },
    /// Area the app paints itself (see [`crate::widgets::canvas`]).
    Canvas {
        /// Canvas description (painter, event handler...).
        canvas: Canvas<Msg>,
    },
    /// Tab bar (U-TABS): a leaf element; the tabs are sub-areas computed by `widgets::tabs::TabStrip`.
    TabBar(TabBar<Msg>),
    /// Single-line text input (U8b, see [`crate::widgets::text_input`]): a leaf element.
    TextInput(TextInput<Msg>),
    /// Grouped list (U-LIST): a container that stacks [`ElementKind::ListEntry`] in a column; built with
    /// [`Element::list`]. Focusable (one Tab stop for the whole list).
    List,
    /// One row of a list (U-LIST): a group header or an item; a leaf element `controls.list_row_height` tall, built by
    /// [`Element::list`].
    ListEntry(ListEntry<Msg>),
    /// Multi-line text editor (U-MULTILINE-EDITOR, see [`crate::widgets::text_area`]): a leaf element.
    TextArea(TextArea<Msg>),
    /// Virtual list (U-VIRTUAL-LIST, see [`crate::widgets::virtual_list`]): a container for which `UiApp` itself builds
    /// the [`ElementKind::ListEntry`] around the viewport; built with [`Element::virtual_list`].
    VirtualList(VirtualList<Msg>),
    /// Experimental: Panes separated by draggable dividers (U-SPLIT, see [`crate::widgets::split`]): the children are
    /// pane, divider, pane...; built with [`Element::split_pane`].
    SplitPane(SplitSpec<Msg>),
    /// Experimental: One divider of [`ElementKind::SplitPane`], built by [`Element::split_pane`]. Focusable with the
    /// keyboard; placed outside `split_pane` it does nothing.
    Splitter(SplitAxis),
    /// Experimental: Image (U-IMAGE, see [`crate::widgets::image`]): a leaf element, no focus; built with
    /// [`Element::image`].
    Image(Image),
    /// Experimental: Table (U-TABLE, see [`crate::widgets::table`]): the first child is the header (`split_pane`), the
    /// next is a scroll area containing the list of rows; built with [`Element::table`].
    Table,
    /// Experimental: Labeled checkbox (U-CHECKBOX, see [`crate::widgets::checkbox`]); built with [`Element::checkbox`].
    Checkbox(Checkbox<Msg>),
    /// Experimental: Labeled on/off switch (U-FORMS, see [`crate::widgets::switch`]); built with [`Element::switch`].
    Switch(Switch<Msg>),
    /// Experimental: Determinate progress bar (U-FORMS, see [`crate::widgets::progress`]): a leaf element, takes no
    /// input; built with [`Element::progress_bar`].
    ProgressBar(ProgressBar),
    /// Experimental: Exactly-one-choice group (U-FORMS, see [`crate::widgets::radio`]): a container that stacks
    /// [`ElementKind::Radio`] in a column, one Tab stop; built with [`Element::radio_group`].
    RadioGroup(RadioSpec<Msg>),
    /// Experimental: One item of [`ElementKind::RadioGroup`], built by [`Element::radio_group`]. Not focusable; placed
    /// outside a group it does nothing.
    Radio(Radio),
    /// Experimental: Slider that selects a number (U-FORMS, see [`crate::widgets::slider`]): a leaf element, focusable;
    /// built with [`Element::slider`].
    Slider(Slider<Msg>),
    /// Experimental: Composable panel frame (U-DOCK, see [`crate::widgets::dock`]): the children are the tab bar,
    /// content and dividers of every pane, laid out flat in tree order; built with [`Element::dock`].
    Dock(DockParts<Msg>),
    /// Experimental: Overlay anchored to a widget or a point (U-POPUP, see [`crate::widgets::popup`]); built with
    /// [`Element::popup`], has exactly one child, the content.
    #[non_exhaustive]
    Popup {
        /// Where the content attaches.
        anchor: Anchor,
        /// Message emitted when the user clicks outside the content or presses Esc (`None`: there is nothing to emit,
        /// but the overlay still blocks what is underneath).
        on_dismiss: Option<Msg>,
        /// Key of the widget that receives focus when the popup opens (`None`, or not found: the first focusable
        /// widget).
        initial_focus: Option<Key>,
        /// The content is no narrower than the anchor.
        match_width: bool,
    },
    /// Experimental: Text made of styled runs that the user can select and copy (U-RICH-TEXT, see
    /// [`crate::widgets::rich_text`]): a leaf element; built with [`Element::rich_text`].
    RichText(RichText),
}

impl<Msg> ElementKind<Msg> {
    /// Experimental: Stable kind name (used to tell whether old state is still valid for the new widget).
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
            Self::RichText(_) => "rich_text",
        }
    }
}

/// Experimental: The navigation key groups a widget **keeps for itself** while focused, instead of letting the UI use
/// them (for example a terminal canvas keeps Tab, Esc and the arrows for the program running inside it).
///
/// Keys outside every group (letters, digits, Space, F1..F12...) always reach the focused widget; exception:
/// ContextMenu and Shift+F10 when it or an ancestor has [`Element::on_context_menu`] (a canvas with an event handler
/// still receives them first). App-level shortcuts ([`Ui::on_key`](crate::runtime::Ui::on_key)) and the focus-escape
/// chord (default `Ctrl+Shift+F6`) always run FIRST, so a widget that keeps every key still does not trap the user.
///
/// The struct is `#[non_exhaustive]`: build it with [`KeyCapture::NONE`], [`KeyCapture::ALL`] or the `with_*`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct KeyCapture {
    /// Tab (including Shift+Tab).
    pub tab: bool,
    /// Escape.
    pub escape: bool,
    /// The four arrow keys.
    pub arrows: bool,
    /// Enter.
    pub enter: bool,
    /// PageUp and PageDown.
    pub page_keys: bool,
    /// Home and End.
    pub home_end: bool,
}

impl KeyCapture {
    /// Experimental: Keeps no key (default): the UI uses every navigation key.
    pub const NONE: Self = Self {
        tab: false,
        escape: false,
        arrows: false,
        enter: false,
        page_keys: false,
        home_end: false,
    };

    /// Experimental: Keeps every navigation key group.
    pub const ALL: Self = Self {
        tab: true,
        escape: true,
        arrows: true,
        enter: true,
        page_keys: true,
        home_end: true,
    };

    /// Experimental: Sets the Tab group.
    #[must_use]
    pub const fn with_tab(mut self, yes: bool) -> Self {
        self.tab = yes;
        self
    }

    /// Experimental: Sets the Escape group.
    #[must_use]
    pub const fn with_escape(mut self, yes: bool) -> Self {
        self.escape = yes;
        self
    }

    /// Experimental: Sets the arrow group.
    #[must_use]
    pub const fn with_arrows(mut self, yes: bool) -> Self {
        self.arrows = yes;
        self
    }

    /// Experimental: Sets the Enter group.
    #[must_use]
    pub const fn with_enter(mut self, yes: bool) -> Self {
        self.enter = yes;
        self
    }

    /// Experimental: Sets the PageUp/PageDown group.
    #[must_use]
    pub const fn with_page_keys(mut self, yes: bool) -> Self {
        self.page_keys = yes;
        self
    }

    /// Experimental: Sets the Home/End group.
    #[must_use]
    pub const fn with_home_end(mut self, yes: bool) -> Self {
        self.home_end = yes;
        self
    }

    /// Experimental: Whether `key` belongs to a kept group (modifiers are ignored: `Shift+Tab` counts as Tab). Keys
    /// outside every navigation group always return `false` (they need no keeping, as they always reach the widget).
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

/// Experimental: Element-level interaction properties (set with [`Element::focusable`], [`Element::key_capture`],
/// [`Element::cursor_icon`], [`Element::focus_ring`]); `dispatch` reads them when hit-testing and routing keys, `paint`
/// reads `focus_ring_hidden`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct InteractionProps {
    /// `Some` is the user's intent; `None` uses the default of the widget kind (button: focusable; others: not).
    pub focusable: Option<bool>,
    /// The key groups the widget keeps while focused.
    pub key_capture: KeyCapture,
    /// Cursor shape on hover; `None` uses the default of the widget kind (button: hand; others: arrow).
    pub cursor: Option<CursorIcon>,
    /// Never draw the focus ring of this element (see [`Element::focus_ring`]).
    pub focus_ring_hidden: bool,
}

/// Experimental: A node of the interface description tree: conceptually immutable (rebuilt on every `view`), generic
/// over the message `Msg` that widgets can emit.
///
/// Children are allowed on every kind at this layer; what children mean for `Label`/`Button` is decided by layout (U3).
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
    /// Vùng cuộn: báo cho app khi vị trí "đang ở cuối" đổi.
    on_end_change: Option<Callback<bool, Msg>>,
}

impl<Msg> Element<Msg> {
    /// Experimental: Creates an element with no key and no children.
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
            on_end_change: None,
        }
    }

    fn container(kind: ElementKind<Msg>, children: Vec<Self>) -> Self {
        Self {
            children,
            ..Self::new(kind)
        }
    }

    /// Experimental: Text label.
    pub fn label(text: impl Into<String>) -> Self {
        Self::new(ElementKind::Label { text: text.into() })
    }

    /// Experimental: Push button that emits `on_press` when pressed.
    pub fn button(label: impl Into<String>, on_press: Msg) -> Self {
        Self::new(ElementKind::Button {
            label: label.into(),
            on_press: Some(on_press),
        })
    }

    /// Experimental: Frame containing `children`.
    ///
    /// Default style: `surface` background (set `.surface(SurfaceRole::None)` to make it transparent).
    pub fn panel(children: Vec<Self>) -> Self {
        let mut panel = Self::container(ElementKind::Panel, children);
        panel.style.surface = SurfaceRole::Surface;
        panel
    }

    /// Experimental: Horizontal row.
    pub fn row(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Row, children)
    }

    /// Experimental: Vertical column.
    pub fn column(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Column, children)
    }

    /// Experimental: Layer stack.
    pub fn stack(children: Vec<Self>) -> Self {
        Self::container(ElementKind::Stack, children)
    }

    /// Experimental: Vertical scroll area (U7). Clips children to its rect and shifts them by the widget's scroll
    /// offset (runtime state, [`UiRuntime::scroll_offset`](crate::runtime::UiRuntime::scroll_offset)), clamped to
    /// `[0, content - viewport]`; it has a 6 dp scrollbar thumb when the content is longer than the viewport **and**
    /// the thumb still has at least one physical pixel of travel in the track (a track only about `controls.min_target`
    /// tall has none: only the wheel and keys scroll, see [`ScrollInfo::thumb`](crate::layouts::ScrollInfo::thumb)).
    /// **The height must be constrained** (`.height(Length::Fixed(..))`, `Fill` in a parent that has a height, or
    /// `.max_size(..)`): with `Hug` it is as tall as its content and there is nothing to scroll.
    ///
    /// Scrolls with the wheel/touchpad (goes to the innermost `ScrollView` under the pointer that can still scroll), by
    /// dragging the scrollbar, and, while focused, with PageUp/PageDown/Home/End/arrows. Tab reaches every widget
    /// inside it, including widgets outside the viewport, and scrolls that widget into view. A `ScrollView` **is not
    /// focusable by default**: set [`Element::focusable`]`(true)` when the content has no focusable widget (text only)
    /// so it can be scrolled with the keyboard. `UiCx::scroll_into_view` scrolls to a widget at the app's request.
    pub fn scroll_view(children: Vec<Self>) -> Self {
        Self::container(ElementKind::ScrollView, children)
    }

    /// Experimental: Horizontal scroll area (ui#96): arranges children like [`Element::row`], clips them to its rect
    /// and shifts them left by the scroll offset. Everything said at [`Element::scroll_view`] holds for it along the
    /// horizontal axis: the scrollbar sits against the bottom edge, the **width** must be constrained, and it is not
    /// focusable by default. A `Fill` child fills the viewport but is no narrower than its natural width, so an
    /// [`Element::table`] placed in here scrolls horizontally instead of shrinking columns when space is short.
    ///
    /// Scrolls with a horizontal wheel, touchpad, or Shift plus a vertical wheel; while focused, ←/→, PageUp/PageDown,
    /// Home/End.
    ///
    /// **Two axes:** put a `scroll_view` with its own width inside as a child. A diagonal touchpad event scrolls both,
    /// and the vertical scrollbar of the `scroll_view` always stays within the viewport of the `scroll_row`.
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

    /// Experimental: Sets an explicit key (see the rules at `crate::runtime`).
    #[must_use]
    pub fn with_key(mut self, key: impl Into<Key>) -> Self {
        self.key = Some(key.into());
        self
    }

    /// Experimental: Appends a child at the end.
    #[must_use]
    pub fn with_child(mut self, child: Self) -> Self {
        self.children.push(child);
        self
    }

    /// Experimental: The explicit key, if any.
    pub fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    /// Experimental: The kind and data of the element.
    pub fn kind(&self) -> &ElementKind<Msg> {
        &self.kind
    }

    /// Experimental: Stable kind name, see [`ElementKind::tag`].
    pub fn tag(&self) -> &'static str {
        self.kind.tag()
    }

    /// Experimental: The children in order.
    pub fn children(&self) -> &[Self] {
        &self.children
    }

    /// Các con, để `UiApp` thay hàng của danh sách ảo (`widgets::virtual_list::fill`).
    pub(crate) fn children_mut(&mut self) -> &mut Vec<Self> {
        &mut self.children
    }

    /// Experimental: Sets the width.
    #[must_use]
    pub fn width(mut self, w: Length) -> Self {
        self.layout.width = w;
        self
    }

    /// Experimental: Sets the height.
    #[must_use]
    pub fn height(mut self, h: Length) -> Self {
        self.layout.height = h;
        self
    }

    /// Experimental: Sets `Length::Fill(1.0)` for both width and height.
    ///
    /// On the parent's main axis the element shares the remaining space with other `Fill` siblings with weight 1; on
    /// the cross axis the element fills the parent's content area (see [`layout`](crate::layouts::layout)).
    #[must_use]
    pub fn fill(mut self) -> Self {
        self.layout.width = Length::Fill(1.0);
        self.layout.height = Length::Fill(1.0);
        self
    }

    /// Experimental: Sets the padding. Calling this (even with `Insets::ZERO`) replaces the default padding of the
    /// widget kind (`Panel`, `Button`).
    #[must_use]
    pub fn padding(mut self, p: Insets) -> Self {
        self.layout.padding = p;
        self.padding_set = true;
        self
    }

    /// Experimental: Sets the spacing between children (dp).
    #[must_use]
    pub fn gap(mut self, g: f32) -> Self {
        self.layout.gap = g;
        self
    }

    /// Experimental: Aligns children on the cross axis.
    #[must_use]
    pub fn align(mut self, a: Align) -> Self {
        self.layout.align = a;
        self
    }

    /// Experimental: Distributes children along the main axis.
    #[must_use]
    pub fn justify(mut self, j: Justify) -> Self {
        self.layout.justify = j;
        self
    }

    /// Experimental: Sets the minimum size (dp).
    #[must_use]
    pub fn min_size(mut self, s: Size) -> Self {
        self.layout.min = s;
        self
    }

    /// Experimental: Sets the maximum size (dp).
    #[must_use]
    pub fn max_size(mut self, s: Size) -> Self {
        self.layout.max = s;
        self
    }

    /// Experimental: Makes a [`scroll_view`](Self::scroll_view) or [`scroll_row`](Self::scroll_row) stay at its end while
    /// its content grows, for a chat or a log; default `false`. Other kinds ignore it. A list, a virtual list or a table
    /// scrolls in the scroll area around it, so set it there.
    ///
    /// - The area starts at the end, and stays there when the content grows or shrinks or the area changes size.
    /// - It stops as soon as the user scrolls back, by any distance: wheel, touchpad, scroll bar or keys. The content they
    ///   are reading then does not move when more is added after it.
    /// - In a `scroll_view` it does not move either when content is added, removed or resized **before** it, such as older
    ///   messages. This needs keys: the first visible widget with a key, or row of a virtual list, keeps its place. In a
    ///   `scroll_row` such a change still moves it.
    /// - It resumes when the user returns to the end, when everything fits, or on
    ///   [`UiCx::scroll_to_end`](crate::app::UiCx::scroll_to_end).
    /// - Scrolling back to show a widget (Tab, `UiCx::focus`, `UiCx::scroll_into_view`, typing in a text input) stops it
    ///   too.
    ///
    /// Turning it on while the area is not at the end does not move it, so an application may set it only while a reply
    /// is being written. Use [`on_end_change`](Self::on_end_change) to show a "jump to latest" button.
    ///
    /// ```
    /// use macon_ui::components::Element;
    /// use macon_ui::layouts::Length;
    /// #[derive(Clone)]
    /// enum Msg {
    ///     AtEnd(bool),
    /// }
    /// let lines = vec![Element::label("Hello")];
    /// let chat = Element::scroll_view(lines)
    ///     .with_key("chat")
    ///     .height(Length::Fill(1.0))
    ///     .follow_end(true)
    ///     .on_end_change(Msg::AtEnd);
    /// assert!(chat.layout_props().follow_end);
    /// ```
    #[must_use]
    pub fn follow_end(mut self, yes: bool) -> Self {
        self.layout.follow_end = yes;
        self
    }

    /// Experimental: Cuts the children at the edge of this element, following its rounded corners
    /// ([`radius`](Self::radius), or the default of its kind) and staying inside its border; default `false`. Use it for a
    /// card with a picture or a colored header that reaches its edge.
    ///
    /// - What is cut cannot be clicked either, but the corners count as square for the pointer.
    /// - Scroll areas always cut their children, at a square edge; with `true` that edge follows their radius.
    /// - Children may still draw a focus ring over a rounded corner, so that the ring stays whole.
    /// - The engine follows at most four rounded cuts inside each other, those of a canvas included. Beyond that the
    ///   outermost ones cut a square edge.
    /// - A color of the element can show as a thin line, up to one pixel wide, along a rounded edge that a child covers.
    /// - Modals, popups and elements without children ignore it. An image follows its own radius without this.
    ///
    /// ```
    /// use macon_ui::components::Element;
    /// use macon_ui::layouts::Insets;
    /// let banner: Element<()> = Element::label("Banner");
    /// let card = Element::panel(vec![banner]).padding(Insets::ZERO).radius(12.0).clip_children(true);
    /// assert!(card.layout_props().clip_children);
    /// ```
    #[must_use]
    pub fn clip_children(mut self, yes: bool) -> Self {
        self.layout.clip_children = yes;
        self
    }

    /// Experimental: Message for when a scroll area reaches or leaves its end, whether or not it
    /// [follows the end](Self::follow_end). `f` receives `true` at the end (also when everything fits), `false` when there
    /// is more to see after the visible part.
    ///
    /// It is sent once after the first frame of the area, then after each frame in which the value changed. Keep the value
    /// in the application and show a "jump to latest" button while it is `false`; that button calls
    /// [`UiCx::scroll_to_end`](crate::app::UiCx::scroll_to_end).
    #[must_use]
    pub fn on_end_change(mut self, f: impl Fn(bool) -> Msg + Send + Sync + 'static) -> Self {
        self.on_end_change = Some(Callback::new(f));
        self
    }

    /// Đăng ký của [`Element::on_end_change`], nếu có.
    pub(crate) fn end_change(&self) -> Option<&Callback<bool, Msg>> {
        self.on_end_change.as_ref()
    }

    /// Padding đã được đặt tường minh bằng [`Element::padding`] (layout dùng để biết khi nào thay padding
    /// mặc định của loại widget).
    pub(crate) fn has_explicit_padding(&self) -> bool {
        self.padding_set
    }

    /// Experimental: The layout properties set by builders. `padding` here is the value that was set, **not** including
    /// the default padding of the widget kind (`Panel`, `Button`); the effective content area is `LayoutNode::content`.
    pub fn layout_props(&self) -> &LayoutProps {
        &self.layout
    }

    /// Experimental: Allows (or forbids) the widget to take keyboard focus. By default only buttons, tab bars, text
    /// inputs and canvases with an event handler (see [`Canvas::focusable`](crate::widgets::canvas::Canvas::focusable))
    /// can take focus; the value set here wins over the canvas default. A disabled widget (a button with no message)
    /// never receives focus, whatever this value is. `modal` ([`Element::modal`]) and `popup` ([`Element::popup`])
    /// nodes never receive focus either, not even with `.focusable(true)`: they are focus scopes rather than a stop;
    /// focus goes to a widget inside the content (see [`Modal`](crate::widgets::modal::Modal)).
    ///
    /// # Focus ring
    /// The ring is drawn when the focus comes from the keyboard, not after a mouse click or a touch:
    /// - focus that moves (Tab, a click, [`UiCx::focus`](crate::app::UiCx::focus), a modal or menu that opens or closes)
    ///   shows the ring if the last input was a key press, and before any input (focus set at startup keeps its ring until
    ///   the first press of a mouse button or a touch);
    /// - pressing a mouse button hides it; Tab, the arrow keys, Home, End, PageUp and PageDown, and any key the widget
    ///   itself acts on, show it again. Typing, shortcuts, Escape, modifier keys, and keys kept by
    ///   [`key_capture`](Self::key_capture) do not;
    /// - text inputs and text areas always show it while they have the focus;
    /// - moving the pointer onto an item of an open menu makes that item the active one, without a ring.
    ///
    /// [`ControlTokens::focus_ring_always`](crate::themes::ControlTokens::focus_ring_always) draws the ring for every
    /// focused widget, and [`focus_ring`](Self::focus_ring) turns it off for one. The ring disappears while the window does
    /// not have the focus.
    ///
    /// Focus follows the [`WidgetId`](crate::id::WidgetId): focusable widgets should have `with_key`. Without a key the
    /// id is the position in the parent, so inserting an unkeyed sibling before it makes the id slide and focus
    /// silently moves to another widget of the same kind.
    #[must_use]
    pub fn focusable(mut self, yes: bool) -> Self {
        self.interaction.focusable = Some(yes);
        self
    }

    /// Experimental: Whether this element may draw its focus ring; default `true`. `false` turns off only the ring: the
    /// element still takes the focus and gets its keys. It also wins over
    /// [`ControlTokens::focus_ring_always`](crate::themes::ControlTokens::focus_ring_always), and it does not apply to
    /// children. On a list or a radio group it removes the ring around the active row or option.
    ///
    /// Use it for an element that shows the focus in its own way, such as a terminal with a solid caret when it has the
    /// focus and a hollow one when not. **The application must then show where the focus is**: without any visible sign,
    /// keyboard users cannot tell which element gets their keys (WCAG 2.4.7). A canvas painter reads
    /// [`CanvasPaint::focused`](crate::widgets::canvas::CanvasPaint::focused) for this.
    #[must_use]
    pub fn focus_ring(mut self, yes: bool) -> Self {
        self.interaction.focus_ring_hidden = !yes;
        self
    }

    /// Experimental: The key groups the widget keeps for itself while focused (see [`KeyCapture`]).
    #[must_use]
    pub fn key_capture(mut self, k: KeyCapture) -> Self {
        self.interaction.key_capture = k;
        self
    }

    /// Experimental: Cursor shape on hover over the widget. Set it on the clickable widget, not on its children (a
    /// child with its own `cursor_icon` is itself the pointer target).
    #[must_use]
    pub fn cursor_icon(mut self, c: CursorIcon) -> Self {
        self.interaction.cursor = Some(c);
        self
    }

    /// Experimental: Message for when the user asks for a context menu on the element: a secondary-button press, or the
    /// ContextMenu key or Shift+F10 while the element (or a descendant of it) is focused. `f` receives a point of the
    /// window (dp) to feed straight into [`Anchor::Point`] of a [`Menu`](crate::widgets::menu::Menu); the app opens the
    /// menu in `update`.
    ///
    /// Usable on every element kind, including labels and panels, and does not make the element focusable or a pointer
    /// target. List and table rows have a function of the same name at
    /// [`ListItem`](crate::widgets::list::ListItem::on_context_menu) and
    /// [`TableRow`](crate::widgets::table::TableRow::on_context_menu).
    ///
    /// **Propagation:** goes from the topmost element under the pointer (or the focused element; for a list the active
    /// row) up through the ancestors; the **innermost** element that has registered and is not disabled receives it,
    /// the other ancestors do not. It does not leave the topmost modal or popup. If nobody registered, the event goes
    /// as before (`Ui::on_platform_event`).
    ///
    /// - The message is emitted right at the **press**; the matching release does not reach the app. Focus and the
    ///   selected item do not change.
    /// - While the primary button is held (dragging), pressing the secondary button does not open the menu.
    /// - Keys: the point is the bottom-left corner of the visible part of the focused element (list: of the active
    ///   row).
    /// - A [`Canvas`] with `on_event`: a registration on the canvas itself takes the secondary press, its release and
    ///   the keys, and the event handler does not see them. Without one, the handler receives them, and registrations
    ///   on the ancestors are not called. While the canvas holds the pointer (primary button down), the secondary
    ///   button always goes to the handler. A canvas that needs the button only at times (a terminal whose program
    ///   reads the mouse) registers only in the `view` calls where it wants the menu.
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

    /// Experimental: Short hint shown next to the element when the pointer rests on it, or when it receives focus via
    /// Tab. An empty string means none. Behavior and limits are at [`widgets::tooltip`](crate::widgets::tooltip).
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

    /// Experimental: The current interaction properties.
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
                ElementKind::RichText(rich) => rich.can_select(),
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

    /// Experimental: Sets the text role.
    #[must_use]
    pub fn text_role(mut self, r: TextRole) -> Self {
        self.style.text = r;
        self
    }

    /// Experimental: Sets the text weight, replacing the weight of the text role ([`Element::text_role`]); the order of
    /// the two calls does not matter. Measurement and painting use the same type style, so the element size follows the
    /// bold text correctly.
    ///
    /// Has an effect on exactly the kinds that read [`Element::text_role`]: labels, buttons, checkbox and switch
    /// labels, the text and placeholder of single-line and multi-line inputs. Other kinds ignore it, and child elements
    /// do **not** inherit it: set on a `column`, `table`, `list` or `tab_bar` it changes no text.
    ///
    /// If the font family has no bold face the text is painted as usual, with no error (see [`FontWeight`]).
    #[must_use]
    pub fn font_weight(mut self, w: FontWeight) -> Self {
        self.style.font_weight = Some(w);
        self
    }

    /// Experimental: Sets the text slant. Scope of effect and how it combines with the text role are as for
    /// [`Element::font_weight`]. If the font family has no italic face the engine shears the upright face when painting
    /// (see [`FontStyle`]).
    #[must_use]
    pub fn font_style(mut self, s: FontStyle) -> Self {
        self.style.font_style = Some(s);
        self
    }

    /// Experimental: Sets an explicit text color (instead of the color picked from the background).
    #[must_use]
    pub fn color(mut self, c: ColorRole) -> Self {
        self.style.color = Some(c);
        self
    }

    /// Experimental: Sets the background color.
    #[must_use]
    pub fn surface(mut self, s: SurfaceRole) -> Self {
        self.style.surface = s;
        self
    }

    /// Experimental: Sets the border.
    #[must_use]
    pub fn border(mut self, b: BorderRole) -> Self {
        self.style.border = b;
        self
    }

    /// Experimental: Sets the corner radius (dp).
    #[must_use]
    pub fn radius(mut self, r: f32) -> Self {
        self.style.radius = Some(r);
        self
    }

    /// Experimental: Raises the element with the shadows, background and border of a level of
    /// [`Theme::elevation`](crate::themes::Theme::elevation); default [`Elevation::None`], which changes nothing.
    ///
    /// - The level's background replaces no background or [`SurfaceRole::Surface`]; another
    ///   [`surface`](Self::surface) is kept. Its border is used when the element has none: the outline that a
    ///   [`Tone::Secondary`] button, a modal and a popup have by default is kept.
    /// - Works on containers (panel, row, column, stack, scroll areas, lists), labels, rich text, images, buttons, text
    ///   inputs and text areas; on a modal or a popup it raises the frame around the content. A button takes the shadows
    ///   and the border only (its background follows [`tone`](Self::tone)), a text field the shadows and the background.
    ///   Other kinds ignore it.
    /// - It changes no size: the shadow lies outside the element, over what was painted before it and under what comes
    ///   after it. Leave room for it (`padding`, `gap`) inside a scroll area or a pane, which cut it at their edge.
    ///
    /// ```
    /// use macon_ui::components::{Element, Elevation};
    /// let card: Element<()> = Element::panel(vec![Element::label("Total")]).elevation(Elevation::Low);
    /// assert_eq!(card.style_props().elevation, Elevation::Low);
    /// ```
    #[must_use]
    pub fn elevation(mut self, e: Elevation) -> Self {
        self.style.elevation = e;
        self
    }

    /// Experimental: Sets the button tone.
    #[must_use]
    pub fn tone(mut self, t: Tone) -> Self {
        self.style.tone = t;
        self
    }

    /// Experimental: Turns text wrapping on/off.
    #[must_use]
    pub fn wrap(mut self, yes: bool) -> Self {
        self.style.wrap = yes;
        self
    }

    /// Experimental: Turns disabled on/off. On a `list` node (see [`Element::list`]) it sets disabled on all the
    /// **existing** rows of the list (rows are separate widgets and do not inherit disabled from the parent); rows
    /// added later with `with_child` are not set. On a `radio_group` node ([`Element::radio_group`]) it disables every
    /// item the same way. On a `split_pane` node ([`Element::split_pane`]) it disables every divider the same way, not
    /// the pane contents. On a `dock` node ([`Element::dock`]) it disables every tab bar and divider, not the panel
    /// contents. On a `table` node ([`Element::table`]) it disables the header, dividers and all rows; the body still
    /// scrolls.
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

    /// Experimental: The current style properties.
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
            on_end_change: _,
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
