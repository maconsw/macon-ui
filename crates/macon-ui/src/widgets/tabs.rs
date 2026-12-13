//! Thanh tab ([`TabBar`], U-TABS): mô tả, hình học, vẽ và logic sự kiện thuần.
//!
//! `TabBar` là **một** phần tử lá của cây ([`ElementKind::TabBar`]):
//! các tab không phải `WidgetId` riêng mà là vùng con do [`TabStrip`] tính từ hình chữ nhật của thanh. Vì vậy
//! hình học dùng chung cho vẽ và hit-test nằm ở **một** chỗ ([`TabStrip::compute`]).
//!
//! # Hình học
//!
//! - Cao bằng `controls.tab_bar_height` (sàn chiều cao của layout); rộng mặc định `Length::Fill(1.0)` (đặt bởi
//!   [`Element::tab_bar`]). Chiều rộng `Hug` cho thanh rộng 0 vì lá không có kích thước tự nhiên: dùng `Fill`
//!   hoặc `Fixed`.
//! - Mỗi tab rộng `clamp(rộng_thanh / số_tab, min_width, max_width)`. Khi `số_tab × min_width` vượt bề rộng
//!   thanh thì tab giữ `min_width` và thanh **cuộn ngang**: hai nút ◂ / ▸ (rộng `controls.min_target` = 24 dp,
//!   cao bằng thanh) nằm ở hai đầu, vùng giữa là dải tab; thanh hẹp hơn `3 × min_target` không có nút cuộn (dải tab
//!   là cả thanh, cuộn bằng con lăn và bàn phím). Độ lệch cuộn là `WidgetState::scroll_offset` của node (dp,
//!   ngang), luôn được kẹp vào `[0, max_scroll]` khi dùng.
//! - Tab chọn được đưa vào khung ([`TabStrip::reveal`]): thấy **trọn** khi dải tab rộng ít nhất một tab (thanh tràn
//!   rộng ít nhất `min_width + 2 × min_target`, 144 dp với mặc định); dải hẹp hơn thì mép trái tab căn với mép trái
//!   dải (thấy phần đầu: huy hiệu rồi nhãn).
//! - Chỉ các tab giao với dải tab được vẽ và được tìm khi hit-test (O(số tab thấy được), không phải O(số tab)).
//! - Mọi cạnh tab nằm trên lưới pixel; hai tab kề nhau dùng chung cạnh (không khe hở, không chồng).
//!
//! # Vẽ
//!
//! | Phần | Vẽ |
//! |---|---|
//! | nền thanh | `surface_variant` |
//! | tab chọn | nền `surface` **và** vạch dưới 2 dp `primary` (không chỉ khác màu); chữ `on_surface` |
//! | tab khác | trong suốt, chữ `text_secondary`; có lớp hover `on_surface` khi được báo hover |
//! | huy hiệu trạng thái | icon (`StatusBadge::icon`) và chữ ngắn (nếu có) cùng màu `StatusBadge::color`; **cắt** theo vùng huy hiệu của chính tab (từ mép trái tab tới mép trái nút đóng, hoặc lề phải trong nếu không đóng được; ∩ dải tab ∩ clip tổ tiên): huy hiệu dài hay tab hẹp thì bị cắt, không co, không lấn sang tab kế hay nút đóng; vùng rỗng thì không vẽ |
//! | nút đóng | `Icon::Close`, chỉ hiện ở tab đang chọn hoặc đang hover, khi nằm trọn trong phần thấy được của **chính** tab đó (tab ∩ dải tab ∩ clip của tổ tiên; tab quá hẹp thì không có nút, nút không co) ([`TabBar::close_visible`], hit-test dùng cùng khung); vùng bấm là cả nút, ≥ 24×24 dp, không giao vùng bấm của tab khác |
//! | nút cuộn | glyph ◂ / ▸ `text_secondary`; nút ở đầu không cuộn thêm được, hay bị clip của tổ tiên cắt, thì **không vẽ** và không bấm được |
//!
//! Nhãn không có dấu "…": paint không có số đo chữ, nên nhãn dài bị **cắt** theo vùng nhãn của tab (clip).
//! Vị trí dọc của chữ và độ rộng của huy hiệu dựa trên số đo danh nghĩa (`FixedAdvanceMeasure` 0,5 em, cao
//! 1,25 em), có thể lệch khoảng 1 dp so với chữ thật; chính xác hơn khi `PaintInput` mang `TextMeasure` thật.
//!
//! # Sự kiện
//!
//! Logic sự kiện là các hàm thuần trên [`TabBar`]: [`TabBar::hit_test`], [`TabBar::click`], [`TabBar::key`],
//! [`TabBar::wheel`]; kết quả là [`TabResponse`]. `UiApp` ghép chúng vào luồng sự kiện của U6 (mục "Thanh tab" ở
//! tài liệu của `dispatch`): hover theo tab (`WidgetState::hover_part`), nhấp nút chính và nút giữa, con lăn, bàn
//! phím khi thanh có focus, và đưa tab được chọn vào khung khi tab chọn đổi.
//!
//! # Khung đã vẽ
//!
//! Mọi thứ con trỏ bấm được trên thanh đều đọc từ **một** cấu trúc, `TabFrame` (nội bộ crate): vùng bấm của từng
//! tab đã cắt theo dải tab **và** clip hiệu lực (cả hai chiều), khoá của tab, cờ "nút đóng đã vẽ", hai nút cuộn đã
//! vẽ, tab hover và tab chọn của khung. Vẽ dựng nó rồi vẽ theo nó; `UiApp` giữ đúng khung mà lần vẽ cuối đã dùng và
//! chỉ thay nó khi vẽ khung mới (không thay khi con trỏ di chuyển). Lần nhấn, lần nhả, nút giữa và tab hover của
//! `dispatch` đọc **chính** khung đó, nên thứ người dùng nhấp vào luôn là thứ đang hiện trên màn hình (Codex
//! tabs-r1 #1, tabs-r2 #3, tabs-r3 #1, #2). Các hàm thuần [`TabBar::hit_test`], [`TabBar::click`] và
//! [`TabBar::close_visible`] dựng cùng cấu trúc từ một [`TabStrip`] (thanh không bị tổ tiên cắt).
//!
//! Bàn phím (roving focus: tab đang focus **là** tab đang chọn, nên không có state focus riêng): ←/→ chuyển
//! sang tab trước/sau và chọn ngay (vòng tròn, như mẫu tablist của WAI-ARIA); Home/End; Delete đóng tab đang
//! chọn nếu đóng được; Enter/Space chọn tab hiện tại. Tổ hợp có Ctrl/Alt/Logo không bị xử lý (dành cho phím
//! tắt của ứng dụng, ví dụ `Ctrl+Tab`).

use crate::components::{Element, ElementKind, TextRole};
use crate::engine::display_list::{DisplayList, Primitive, RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Color, Point, Rect, Size};
use crate::engine::input::{Key, Modifiers, NamedKey, PointerButton, ScrollDelta};
use crate::engine::text::TextStyle;
use crate::icons::Icon;
use crate::id::Key as TabKey;
use crate::id::WidgetId;
use crate::layouts::{FixedAdvanceMeasure, Length, TextMeasure, snap_to_pixel};
use crate::paint::{NodeCtx, Painter, has_area, scale_alpha};
use crate::runtime::WidgetState;
use crate::themes::{ColorRole, Theme};
use core::ops::Range;

/// Bề rộng tối thiểu mặc định của một tab (dp).
const DEFAULT_MIN_WIDTH: f32 = 96.0;
/// Bề rộng tối đa mặc định của một tab (dp).
const DEFAULT_MAX_WIDTH: f32 = 220.0;
/// Vùng bấm tối thiểu (dp) khi theme không hợp lệ (WCAG 2.5.8).
const FALLBACK_MIN_TARGET: f32 = 24.0;
/// Bề dày vạch dưới của tab đang chọn (dp).
const INDICATOR_DP: f32 = 2.0;
/// Số dp mỗi "dòng" của con lăn khi cuộn ngang.
const WHEEL_LINE_DP: f32 = 48.0;
/// Glyph nút cuộn sang trái (◂); `Icon` chưa có biến thể này.
const PREV_GLYPH: &str = "\u{25C2}";
/// Glyph dự phòng của nút cuộn sang phải (▸) nếu `Icon::ChevronRight` không có glyph.
const NEXT_GLYPH_FALLBACK: &str = "\u{25B8}";
/// Tỉ lệ cỡ chữ của glyph nút cuộn so với cạnh hộp (cùng tỉ lệ với `icons`).
const GLYPH_RATIO: f32 = 0.75;
/// Sai số so sánh vị trí cuộn (dp).
const SCROLL_EPS: f32 = 1.0e-3;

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

/// Experimental: Thanh tab. Dựng bằng [`TabBar::new`] rồi đưa vào [`Element::tab_bar`].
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

    /// Experimental: Nút đóng của tab `index` có **hiện** không (thanh không bị tổ tiên cắt): tab đóng được, đang
    /// chọn hoặc đang được trỏ (`hovered`), và nút nằm trọn trong phần thấy được của **chính** tab đó (tab ∩ dải tab
    /// của `strip`): tab hẹp hơn nút cộng `spacing.xs` không có nút đóng (nút không co dưới `min_target`). Là cờ
    /// "nút đóng đã vẽ" của khung tính từ `strip` (cùng cấu trúc mà vẽ và hit-test dùng, xem phần "Khung đã vẽ" ở
    /// đầu module): nút không hiện thì nhấp nút chính vào chỗ của nó là nhấp vào thân tab (chọn). Đóng bằng Delete
    /// (tab đang chọn) và nhấp giữa không phụ thuộc điều kiện này.
    pub fn close_visible(&self, strip: &TabStrip, index: usize, hovered: Option<usize>) -> bool {
        TabFrame::from_strip(self, strip.clone(), None, strip.scroll, hovered)
            .tab(index)
            .is_some_and(|t| t.close.is_some())
    }

    /// Experimental: Hình học của thanh khi vẽ trong `rect` với độ lệch cuộn `scroll_offset` (xem
    /// [`TabStrip::compute`]).
    pub fn strip(&self, rect: Rect, scroll_offset: f32, theme: &Theme, scale: f32) -> TabStrip {
        TabStrip::compute(
            rect,
            self.tabs.len(),
            self.min_width,
            self.max_width,
            scroll_offset,
            theme,
            scale,
        )
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Thanh tab. Chiều rộng mặc định `Length::Fill(1.0)`; chiều cao là
    /// `controls.tab_bar_height`.
    pub fn tab_bar(t: TabBar<Msg>) -> Self {
        Self::new(ElementKind::TabBar(t)).width(Length::Fill(1.0))
    }
}

/// Experimental: Vùng bấm được của thanh tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum TabHit {
    /// Thân tab thứ `n` (chọn).
    Tab(usize),
    /// Nút đóng của tab thứ `n` (chỉ khi tab đóng được).
    Close(usize),
    /// Nút ◂ (chỉ khi cuộn sang trái được).
    ScrollPrev,
    /// Nút ▸ (chỉ khi cuộn sang phải được).
    ScrollNext,
}

/// Đích của một lần nhấn nút chính trên thanh tab: như [`TabHit`] nhưng tab được nhận diện theo **khoá**
/// ([`Tab::key`]), không theo chỉ số. Giữa lần nhấn và lần nhả app có thể dựng lại thanh với tab chèn, xoá hay đổi
/// chỗ; khi đó chỉ số cũ trỏ sang một tab khác.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum TabTarget {
    /// Thân tab có khoá này.
    Tab(TabKey),
    /// Nút đóng của tab có khoá này.
    Close(TabKey),
    /// Nút ◂.
    ScrollPrev,
    /// Nút ▸.
    ScrollNext,
}

/// Experimental: Kết quả xử lý một sự kiện trên thanh tab.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum TabResponse<Msg> {
    /// Không xử lý: sự kiện đi tiếp tới widget khác.
    Ignored,
    /// Chọn tab `index`: app nhận `msg` (`on_select` của tab). Nên cuộn tới tab đó bằng [`TabStrip::reveal`].
    Select {
        /// Chỉ số tab.
        index: usize,
        /// Thông điệp phát ra.
        msg: Msg,
    },
    /// Đóng tab `index`: app nhận `msg` (`on_close` của tab), không nhận `on_select`.
    Close {
        /// Chỉ số tab.
        index: usize,
        /// Thông điệp phát ra.
        msg: Msg,
    },
    /// Đổi độ lệch cuộn thành giá trị này (dp, đã kẹp): ghi vào `WidgetState::scroll_offset`.
    Scroll(f32),
}

impl<Msg: Clone> TabBar<Msg> {
    /// Experimental: Vùng bấm tại `position` (dp, cùng hệ toạ độ với `strip`). `None` nếu ngoài thanh, ở vùng
    /// trống, hoặc ở nút cuộn không dùng được. `hovered` là tab đang được vẽ ở trạng thái hover (như ở vẽ):
    /// [`TabHit::Close`] chỉ khi nút đóng đang hiện ([`TabBar::close_visible`]). Tính trên khung của `strip` (thanh
    /// không bị tổ tiên cắt), cùng cấu trúc mà `UiApp` vẽ và hit-test.
    pub fn hit_test(
        &self,
        strip: &TabStrip,
        position: Point,
        hovered: Option<usize>,
    ) -> Option<TabHit> {
        if !strip.bar.contains(position) {
            return None;
        }
        TabFrame::from_strip(self, strip.clone(), None, strip.scroll, hovered).hit(position)
    }

    /// Experimental: Một cú nhấp hoàn chỉnh (nhấn rồi nhả tại cùng vị trí) bằng `button` tại `position`;
    /// `hovered` như ở [`TabBar::hit_test`].
    ///
    /// - Nút chính: thân tab → chọn; nút đóng đang hiện → đóng (không chọn); nút cuộn → cuộn một tab.
    /// - Nút giữa: đóng tab dưới con trỏ nếu đóng được (kể cả khi trỏ vào chỗ nút đóng, hiện hay không).
    /// - Nút khác: không xử lý.
    pub fn click(
        &self,
        strip: &TabStrip,
        position: Point,
        button: PointerButton,
        hovered: Option<usize>,
    ) -> TabResponse<Msg> {
        if !strip.bar.contains(position) {
            return TabResponse::Ignored;
        }
        let frame = TabFrame::from_strip(self, strip.clone(), None, strip.scroll, hovered);
        match button {
            PointerButton::Primary => frame
                .hit(position)
                .map_or(TabResponse::Ignored, |hit| self.respond(hit, strip)),
            PointerButton::Middle => frame
                .tab_at(position)
                .map_or(TabResponse::Ignored, |t| self.close(t.index)),
            _ => TabResponse::Ignored,
        }
    }

    /// Experimental: Phím nhấn khi thanh có focus (xem phần "Sự kiện" ở đầu module). Chỉ dùng cho sự kiện
    /// nhấn (không dùng cho nhả).
    pub fn key(&self, key: &Key, modifiers: &Modifiers) -> TabResponse<Msg> {
        if modifiers.ctrl || modifiers.alt || modifiers.logo || self.tabs.is_empty() {
            return TabResponse::Ignored;
        }
        let count = self.tabs.len();
        let current = self.selected_index();
        let target = match key {
            Key::Named(NamedKey::ArrowRight) => Some(current.map_or(0, |i| (i + 1) % count)),
            Key::Named(NamedKey::ArrowLeft) => {
                Some(current.map_or(count - 1, |i| (i + count - 1) % count))
            }
            Key::Named(NamedKey::Home) => Some(0),
            Key::Named(NamedKey::End) => Some(count - 1),
            Key::Named(NamedKey::Enter | NamedKey::Space) => return self.activate_current(current),
            Key::Character(s) if s == " " => return self.activate_current(current),
            Key::Named(NamedKey::Delete) => {
                return current.map_or(TabResponse::Ignored, |i| self.close(i));
            }
            _ => None,
        };
        target.map_or(TabResponse::Ignored, |i| self.select(i))
    }

    /// Experimental: Con lăn tại thanh. Trục ngang (`x`) cuộn thẳng; con lăn dọc (`y`) cũng cuộn ngang (`y < 0`,
    /// tức cuộn xuống, đi sang phải). Không cuộn được (không tràn, hoặc đã ở đầu mút) thì `Ignored` để sự kiện
    /// đi tiếp.
    pub fn wheel(&self, strip: &TabStrip, delta: ScrollDelta) -> TabResponse<Msg> {
        let (x, y, unit) = match delta {
            ScrollDelta::Lines { x, y } => (x, y, WHEEL_LINE_DP),
            ScrollDelta::Points { x, y } => (x, y, 1.0),
        };
        let amount = if x.is_finite() && x != 0.0 {
            x
        } else if y.is_finite() {
            -y
        } else {
            0.0
        };
        if !strip.overflow || amount == 0.0 {
            return TabResponse::Ignored;
        }
        // f64: `f32::MAX × 48` không tràn thành vô cực (vô cực sẽ bị kẹp sai hướng).
        scroll_to(
            strip,
            f64::from(strip.scroll) + f64::from(amount) * f64::from(unit),
        )
    }

    /// Kết quả của cú nhấp nút chính vào vùng `hit` của một khung đã vẽ: chọn, đóng, hay cuộn một tab từ độ lệch của
    /// `strip` (độ lệch **hiện hành**, để hai cú nhấp ▸ trước một khung mới vẫn cộng dồn).
    pub(crate) fn respond(&self, hit: TabHit, strip: &TabStrip) -> TabResponse<Msg> {
        let step = f64::from(strip.tab_width);
        match hit {
            TabHit::Tab(index) => self.select(index),
            TabHit::Close(index) => self.close(index),
            TabHit::ScrollPrev => scroll_to(strip, f64::from(strip.scroll) - step),
            TabHit::ScrollNext => scroll_to(strip, f64::from(strip.scroll) + step),
        }
    }

    /// Thông điệp đóng của tab `index` nếu tab đó còn có khoá `key` (nút giữa).
    pub(crate) fn close_keyed(&self, index: usize, key: &TabKey) -> TabResponse<Msg> {
        if self.tabs.get(index).is_some_and(|t| t.key == *key) {
            self.close(index)
        } else {
            TabResponse::Ignored
        }
    }

    fn select(&self, index: usize) -> TabResponse<Msg> {
        self.tabs
            .get(index)
            .map_or(TabResponse::Ignored, |t| TabResponse::Select {
                index,
                msg: t.on_select.clone(),
            })
    }

    fn close(&self, index: usize) -> TabResponse<Msg> {
        self.tabs
            .get(index)
            .and_then(|t| t.on_close.clone())
            .map_or(TabResponse::Ignored, |msg| TabResponse::Close {
                index,
                msg,
            })
    }

    fn activate_current(&self, current: Option<usize>) -> TabResponse<Msg> {
        current.map_or(TabResponse::Ignored, |i| self.select(i))
    }
}

/// Tab đang được vẽ ở trạng thái hover theo state của thanh: `hover_part` khi thanh đang hover. `UiApp` ghi
/// `hover_part` **một lần mỗi khung**, ngay trước khi vẽ (`dispatch::commit_hover`), nên giá trị này là hover của khung
/// đang vẽ; dispatch không đọc nó mà đọc `TabFrame` đã vẽ.
pub(crate) fn painted_hover(state: Option<&WidgetState>) -> Option<usize> {
    state.filter(|s| s.hovered).and_then(|s| s.hover_part)
}

/// `Scroll(offset)` với `offset` kẹp vào `[0, max_scroll]`; `Ignored` nếu không đổi. `wanted` là f64 hữu hạn
/// (độ lệch f32 cộng một bước f32), kẹp **trước** khi đổi về f32 nên bước rất lớn vẫn đi đúng hướng.
fn scroll_to<Msg>(strip: &TabStrip, wanted: f64) -> TabResponse<Msg> {
    let max = f64::from(strip.max_scroll);
    let next = if wanted.is_nan() || wanted <= 0.0 {
        0.0
    } else if wanted >= max {
        strip.max_scroll
    } else {
        wanted as f32
    };
    if (next - strip.scroll).abs() <= SCROLL_EPS {
        TabResponse::Ignored
    } else {
        TabResponse::Scroll(next)
    }
}

fn finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}

/// Giá trị dương hữu hạn, ngược lại `fallback`.
fn positive_or(v: f32, fallback: f32) -> f32 {
    if v.is_finite() && v > 0.0 {
        v
    } else {
        fallback
    }
}

/// Đo danh nghĩa (0,5 em mỗi ký tự, cao 1,25 em): paint chưa có số đo chữ thật.
pub(crate) fn nominal(text: &str, style: &TextStyle) -> Size {
    FixedAdvanceMeasure::new(0.5).measure(text, style)
}

/// Experimental: Hình học của thanh tab trong một hình chữ nhật cụ thể: nguồn **duy nhất** cho vẽ và hit-test.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TabStrip {
    bar: Rect,
    strip: Rect,
    tab_width: f32,
    scroll: f32,
    max_scroll: f32,
    overflow: bool,
    /// Có hai nút cuộn (tràn **và** đủ chỗ, xem [`TabStrip::compute`]).
    buttons: bool,
    count: usize,
    button_width: f32,
    pad: f32,
    gap: f32,
    icon: f32,
    close_side: f32,
    scale: f32,
    text: TextStyle,
}

/// Các ô bên trong một tab (toạ độ dp tuyệt đối).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabSlots {
    pub(crate) icon: Option<Rect>,
    pub(crate) badge_text: Option<Point>,
    /// Vùng được vẽ của huy hiệu (icon và chữ): từ mép trái của **chính** tab tới mép trái nút đóng (hoặc tới lề
    /// phải trong của tab nếu không đóng được), cao bằng tab. Huy hiệu quá dài bị cắt ở đây, không lấn sang tab
    /// kế hay vùng nút đóng (Codex tabs-r5 #1).
    pub(crate) badge: Rect,
    pub(crate) label: Rect,
}

impl TabStrip {
    /// Experimental: Tính hình học cho `count` tab trong `bar` (hình chữ nhật của node, dp), bề rộng tab trong
    /// `[min_width, max_width]` và độ lệch cuộn `scroll_offset` (được kẹp). Không panic với đầu vào bất kỳ.
    ///
    /// Khi tràn, hai nút cuộn (mỗi nút rộng `min_target`) chỉ có nếu thanh rộng ít nhất `3 × min_target`, tức
    /// còn một dải tab ít nhất `min_target`; hai nút vì thế không bao giờ chồng nhau. Thanh hẹp hơn không có nút
    /// cuộn: dải tab là cả thanh, cuộn bằng con lăn và bàn phím (chọn tab thì tab được đưa vào khung).
    pub fn compute(
        bar: Rect,
        count: usize,
        min_width: f32,
        max_width: f32,
        scroll_offset: f32,
        theme: &Theme,
        scale: f32,
    ) -> Self {
        let controls = &theme.controls;
        let min_target = positive_or(controls.min_target, FALLBACK_MIN_TARGET);
        let bar = Rect::new(
            Point::new(finite(bar.origin.x), finite(bar.origin.y)),
            Size::new(
                finite(bar.size.width).max(0.0),
                finite(bar.size.height).max(0.0),
            ),
        );
        let min_w = positive_or(min_width, DEFAULT_MIN_WIDTH).max(min_target);
        let max_w = positive_or(max_width, DEFAULT_MAX_WIDTH).max(min_w);
        let width = bar.size.width;
        let overflow = count as f32 * min_w > width + SCROLL_EPS;
        let buttons = overflow && width + SCROLL_EPS >= 3.0 * min_target;
        let (strip, tab_width, max_scroll) = if count == 0 {
            (bar, 0.0, 0.0)
        } else if overflow {
            let inset = if buttons { min_target } else { 0.0 };
            let strip_w = (width - 2.0 * inset).max(0.0);
            let strip = Rect::new(
                Point::new(bar.origin.x + inset, bar.origin.y),
                Size::new(strip_w, bar.size.height),
            );
            // Luôn hữu hạn (rất nhiều tab rất rộng cho tích vô cực): độ lệch cuộn đã kẹp cũng hữu hạn.
            let max_scroll = (count as f32 * min_w - strip_w).clamp(0.0, f32::MAX);
            (strip, min_w, max_scroll)
        } else {
            (bar, (width / count as f32).clamp(min_w, max_w), 0.0)
        };
        let close_side = positive_or(controls.tab_close_size, min_target)
            .max(min_target)
            .min(bar.size.height.max(min_target));
        let mut out = Self {
            bar,
            strip,
            tab_width,
            scroll: 0.0,
            max_scroll,
            overflow,
            buttons,
            count,
            button_width: min_target,
            pad: finite(theme.spacing.sm).max(0.0),
            gap: finite(theme.spacing.xs).max(0.0),
            icon: positive_or(controls.icon_size, 16.0),
            close_side,
            scale,
            text: theme.typography.style_for(TextRole::Body),
        };
        out.scroll = out.clamp_scroll(scroll_offset);
        out
    }

    /// Experimental: Hình chữ nhật của cả thanh.
    pub fn bar(&self) -> Rect {
        self.bar
    }

    /// Experimental: Dải chứa các tab (thanh trừ hai nút cuộn khi tràn).
    pub fn strip_rect(&self) -> Rect {
        self.strip
    }

    /// Experimental: Bề rộng một tab (dp).
    pub fn tab_width(&self) -> f32 {
        self.tab_width
    }

    /// Experimental: Độ lệch cuộn hiệu lực (đã kẹp).
    pub fn scroll(&self) -> f32 {
        self.scroll
    }

    /// Experimental: Độ lệch cuộn lớn nhất.
    pub fn max_scroll(&self) -> f32 {
        self.max_scroll
    }

    /// Experimental: Tab có tràn (phải cuộn, có nút ◂ ▸) không.
    pub fn overflow(&self) -> bool {
        self.overflow
    }

    /// Experimental: Có hai nút cuộn ◂ ▸ không: tràn **và** thanh rộng ít nhất `3 × min_target` (xem
    /// [`TabStrip::compute`]).
    pub fn has_scroll_buttons(&self) -> bool {
        self.buttons
    }

    /// Experimental: Số tab.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Experimental: Kẹp `offset` vào `[0, max_scroll]` theo hướng: `+∞` thành `max_scroll`, `-∞` thành 0,
    /// `NaN` thành 0.
    pub fn clamp_scroll(&self, offset: f32) -> f32 {
        if offset.is_nan() {
            0.0
        } else {
            offset.max(0.0).min(self.max_scroll)
        }
    }

    /// Experimental: Cuộn sang trái được không.
    pub fn can_scroll_prev(&self) -> bool {
        self.overflow && self.scroll > SCROLL_EPS
    }

    /// Experimental: Cuộn sang phải được không.
    pub fn can_scroll_next(&self) -> bool {
        self.overflow && self.scroll < self.max_scroll - SCROLL_EPS
    }

    /// Experimental: Nút ◂; rỗng (kích thước 0, không chứa điểm nào) khi không có nút cuộn
    /// ([`has_scroll_buttons`](Self::has_scroll_buttons)).
    pub fn prev_button(&self) -> Rect {
        if !self.buttons {
            return self.empty_rect();
        }
        Rect::new(
            self.bar.origin,
            Size::new(self.button_width, self.bar.size.height),
        )
    }

    /// Experimental: Nút ▸; rỗng khi không có nút cuộn.
    pub fn next_button(&self) -> Rect {
        if !self.buttons {
            return self.empty_rect();
        }
        let w = self.button_width;
        Rect::new(
            Point::new(
                self.bar.origin.x + self.bar.size.width - w,
                self.bar.origin.y,
            ),
            Size::new(w, self.bar.size.height),
        )
    }

    /// Hình chữ nhật rỗng ở đầu dải tab (kết quả của chỉ số ngoài phạm vi, nút không có).
    fn empty_rect(&self) -> Rect {
        Rect::new(
            Point::new(self.strip.origin.x, self.bar.origin.y),
            Size::new(0.0, 0.0),
        )
    }

    fn snap(&self, v: f32) -> f32 {
        snap_to_pixel(v, self.scale)
    }

    /// Experimental: Hình chữ nhật của tab `index` (có thể nằm ngoài dải tab khi đang cuộn: người vẽ phải clip
    /// theo [`strip_rect`](Self::strip_rect)). `index >= count` (kể cả `usize::MAX`) cho hình chữ nhật **rỗng**
    /// (kích thước 0, không chứa điểm nào).
    pub fn tab_rect(&self, index: usize) -> Rect {
        if index >= self.count {
            return self.empty_rect();
        }
        // Tính trên f32 (không `index + 1` trên usize): chỉ số đã nhỏ hơn `count` nên không tràn.
        let i = index as f32;
        let left = self.strip.origin.x + i * self.tab_width - self.scroll;
        let right = self.strip.origin.x + (i + 1.0) * self.tab_width - self.scroll;
        let (x0, x1) = (self.snap(left), self.snap(right));
        Rect::new(
            Point::new(x0, self.bar.origin.y),
            Size::new((x1 - x0).max(0.0), self.bar.size.height),
        )
    }

    /// Experimental: Chỉ số tab có thân chứa `position`, chỉ xét **trong dải tab** (phần tab bị cuộn ra ngoài dải
    /// hay nằm dưới nút cuộn không nhận click). `None` ở nút cuộn, vùng trống hoặc ngoài thanh. O(1).
    pub fn tab_at(&self, position: Point) -> Option<usize> {
        if !self.strip.contains(position) || self.tab_width <= 0.0 || self.count == 0 {
            return None;
        }
        let guess = ((position.x - self.strip.origin.x + self.scroll) / self.tab_width).floor();
        let guess = if guess.is_finite() && guess >= 0.0 {
            (guess as usize).min(self.count - 1)
        } else {
            0
        };
        // Cạnh tab đã snap có thể lệch khỏi phép chia thuần tới 1 pixel: xét cả hai lân cận.
        [Some(guess), guess.checked_sub(1), guess.checked_add(1)]
            .into_iter()
            .flatten()
            .filter(|&i| i < self.count)
            .find(|&i| self.tab_rect(i).contains(position))
    }

    /// Cùng hình học với độ lệch cuộn `offset` (được kẹp): dùng khi độ lệch của state đã đổi sau khung đã vẽ
    /// (con lăn, nút cuộn) để các bước cuộn liên tiếp trước khung kế tiếp vẫn cộng dồn.
    pub(crate) fn rescrolled(&self, offset: f32) -> Self {
        let mut out = self.clone();
        out.scroll = out.clamp_scroll(offset);
        out
    }

    /// Experimental: Nút đóng của tab `index`: hình vuông cạnh `controls.tab_close_size` (không nhỏ hơn
    /// `min_target`), sát mép phải tab, căn giữa theo chiều dọc. Rỗng nếu `index >= count`.
    ///
    /// Đây là chỗ **đặt** nút, chưa phải vùng bấm: tab hẹp hơn cạnh nút cộng `spacing.xs` (ví dụ
    /// `tab_width(24, 24)` với nút 28 dp) cho hình chữ nhật tràn khỏi tab. Nút chỉ hiện và bấm được khi nằm trọn
    /// trong phần thấy được của chính tab đó ([`TabBar::close_visible`]).
    pub fn close_rect(&self, index: usize) -> Rect {
        if index >= self.count {
            return self.empty_rect();
        }
        let tab = self.tab_rect(index);
        let side = self.close_side;
        let x1 = self.snap(tab.origin.x + tab.size.width - self.gap);
        let x0 = self.snap(x1 - side);
        let y0 = self.snap(tab.origin.y + (tab.size.height - side) / 2.0);
        let y1 = self.snap(tab.origin.y + (tab.size.height + side) / 2.0);
        Rect::new(
            Point::new(x0, y0),
            Size::new((x1 - x0).max(0.0), (y1 - y0).max(0.0)),
        )
    }

    /// Experimental: Các chỉ số tab giao với dải tab (chỉ các tab này được vẽ).
    pub fn visible_range(&self) -> Range<usize> {
        if self.count == 0 || self.tab_width <= 0.0 || self.strip.size.width <= 0.0 {
            return 0..0;
        }
        let first = (self.scroll / self.tab_width).floor().max(0.0) as usize;
        let last = ((self.scroll + self.strip.size.width) / self.tab_width)
            .ceil()
            .max(0.0) as usize;
        first.min(self.count)..last.saturating_add(1).min(self.count)
    }

    /// Experimental: Độ lệch cuộn đưa tab `index` vào khung. Gọi sau khi chọn tab bằng bàn phím hoặc khi app đổi
    /// tab chọn.
    ///
    /// - Dải tab rộng ít nhất một tab: độ lệch **nhỏ nhất** đưa tab vào trọn dải (giữ nguyên nếu đã thấy trọn).
    ///   Khi tràn, điều này cần thanh rộng ít nhất `min_width + 2 × min_target` (144 dp với mặc định) nếu có nút cuộn.
    /// - Dải tab hẹp hơn một tab (thanh hẹp hơn mức trên): không vị trí nào thấy trọn tab, nên mép trái tab được căn
    ///   với mép trái dải: phần đầu tab (đệm trong, huy hiệu rồi nhãn) hiện ra. Giá trị không phụ thuộc độ lệch hiện
    ///   tại.
    ///
    /// Luôn idempotent: áp kết quả rồi gọi lại cho cùng tab thì không đổi (`reveal(reveal(x)) == reveal(x)`).
    pub fn reveal(&self, index: usize) -> f32 {
        if !self.overflow || index >= self.count {
            return self.scroll;
        }
        let left = index as f32 * self.tab_width;
        let right = left + self.tab_width;
        let view = self.strip.size.width;
        let wanted = if self.tab_width > view + SCROLL_EPS || left < self.scroll - SCROLL_EPS {
            left
        } else if right > self.scroll + view + SCROLL_EPS {
            right - view
        } else {
            self.scroll
        };
        self.clamp_scroll(wanted)
    }

    /// Các ô bên trong tab `index` có nhãn/huy hiệu như `tab`.
    pub(crate) fn slots<Msg>(&self, index: usize, tab: &Tab<Msg>) -> TabSlots {
        let rect = self.tab_rect(index);
        let mut cursor = rect.origin.x + self.pad;
        let mut icon = None;
        let mut badge_text = None;
        if let Some(status) = &tab.status {
            let top = self.snap(rect.origin.y + (rect.size.height - self.icon) / 2.0);
            let left = self.snap(cursor);
            icon = Some(Rect::new(
                Point::new(left, top),
                Size::new(self.icon, self.icon),
            ));
            cursor = left + self.icon + self.gap;
            if let Some(text) = &status.text {
                let measured = nominal(text, &self.text);
                badge_text = Some(Point::new(
                    self.snap(cursor),
                    self.snap(rect.origin.y + (rect.size.height - measured.height) / 2.0),
                ));
                cursor += measured.width + self.gap;
            }
        }
        let close = tab.on_close.is_some().then(|| self.close_rect(index));
        let right = close.map_or(rect.origin.x + rect.size.width - self.pad, |c| {
            c.origin.x - self.gap
        });
        let left = self.snap(cursor);
        let label = Rect::new(
            Point::new(left, rect.origin.y),
            Size::new((self.snap(right) - left).max(0.0), rect.size.height),
        );
        let badge_left = rect.origin.x;
        let badge = Rect::new(
            Point::new(badge_left, rect.origin.y),
            Size::new((self.snap(right) - badge_left).max(0.0), rect.size.height),
        );
        TabSlots {
            icon,
            badge_text,
            badge,
            label,
        }
    }
}

/// Một tab của `TabFrame`: khoá, phần thân thấy được và nút đóng **đã vẽ**.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FrameTab {
    /// Chỉ số trong `TabBar::tabs` của **cùng** cây đã vẽ.
    pub(crate) index: usize,
    /// Khoá của tab ([`Tab::key`]): đích của lần nhấn được nhận diện bằng nó, không bằng chỉ số.
    pub(crate) key: TabKey,
    /// Phần thân thấy được: tab ∩ dải tab ∩ clip hiệu lực (cả hai chiều). Có thể rỗng (tab ở mép
    /// `visible_range`): khi đó không chứa điểm nào.
    pub(crate) body: Rect,
    /// Nút đóng **đã vẽ**, cũng là vùng bấm của nó: `Some` khi và chỉ khi tab đóng được, đang chọn hoặc đang hover
    /// ở khung này, và nút nằm **trọn** trong `body` của chính tab này (nên trong dải tab ∩ clip hiệu lực, cả chiều
    /// dọc: Codex tabs-r3 #2; không lấn sang tab khác: Codex tabs-r4). Luôn ⊆ `body`.
    pub(crate) close: Option<Rect>,
    /// Tab đóng được (đích của nút giữa).
    pub(crate) closable: bool,
}

/// Khung đã vẽ của **một** thanh tab: vùng bấm đã cắt theo dải tab và clip hiệu lực, khoá của từng tab, cờ "nút đóng
/// đã vẽ", hai nút cuộn đã vẽ, tab hover và tab chọn của khung. Là nguồn **duy nhất** cho:
///
/// - vẽ: `paint` vẽ nút đóng, lớp hover và nút cuộn **từ** cấu trúc này;
/// - mọi quyết định của con trỏ ở `dispatch`: lần nhấn, lần nhả, nút giữa, yêu cầu vẽ lại khi tab hover đổi, và
///   điều kiện huỷ lần nhấn khi khung mới được chốt.
///
/// `UiApp` lưu đúng các khung mà lần vẽ cuối đã dùng (`paint::paint_frames`) và chỉ thay chúng khi vẽ khung mới,
/// không phải khi `PointerMoved` (Codex tabs-r3 #1). Tính trong O(số tab thấy được).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TabFrame {
    /// Hình học (độ lệch đã kẹp) của khung.
    pub(crate) strip: TabStrip,
    /// `WidgetState::scroll_offset` (chưa kẹp) mà khung được vẽ với: `dispatch::settle_tabs` so nó với state lúc
    /// dựng khung sau để biết người dùng đã cuộn sau lần vẽ chưa.
    pub(crate) scroll_input: f32,
    /// Các tab của `strip.visible_range()`, theo thứ tự chỉ số.
    pub(crate) tabs: Vec<FrameTab>,
    /// Nút ◂ đã vẽ (dùng được và nằm trọn trong clip hiệu lực), cũng là vùng bấm của nó.
    pub(crate) prev: Option<Rect>,
    /// Nút ▸ đã vẽ.
    pub(crate) next: Option<Rect>,
    /// Tab vẽ ở trạng thái hover.
    pub(crate) hovered: Option<usize>,
    /// Chỉ số tab chọn ([`TabBar::selected_index`]).
    pub(crate) selected: Option<usize>,
    /// Khoá tab chọn ([`TabBar::selected_key`]).
    pub(crate) selected_key: Option<TabKey>,
    /// Tab chọn nằm ở chỗ [`TabStrip::reveal`] đặt nó (trong dải đã vẽ: trọn tab, hay mép trái khi dải hẹp hơn tab).
    pub(crate) selected_revealed: bool,
}

impl TabFrame {
    /// Khung của `bar` trong `rect` (layout) cắt theo `clip` (`LayoutNode::clip`, đã giao mọi tổ tiên), với độ lệch
    /// `scroll_offset` (state) và tab hover `hovered`.
    pub(crate) fn compute<Msg>(
        bar: &TabBar<Msg>,
        rect: Rect,
        clip: Option<Rect>,
        scroll_offset: f32,
        hovered: Option<usize>,
        theme: &Theme,
        scale: f32,
    ) -> Self {
        let strip = bar.strip(rect, scroll_offset, theme, scale);
        Self::from_strip(bar, strip, clip, scroll_offset, hovered)
    }

    /// Khung từ hình học `strip` đã tính.
    pub(crate) fn from_strip<Msg>(
        bar: &TabBar<Msg>,
        strip: TabStrip,
        clip: Option<Rect>,
        scroll_input: f32,
        hovered: Option<usize>,
    ) -> Self {
        // Clip hiệu lực: clip của node (đã giao mọi tổ tiên) giao thanh; dải tab cắt thêm hai nút cuộn.
        let clip = clip_to(clip, strip.bar);
        let view = intersect(strip.strip, clip);
        let selected = bar.selected_index;
        let tabs = strip
            .visible_range()
            .map_while(|index| {
                let tab = bar.tabs.get(index)?;
                let closable = tab.on_close.is_some();
                let body = intersect(strip.tab_rect(index), view);
                let close = strip.close_rect(index);
                // × chỉ hiện khi nằm trọn trong thân thấy được của **chính** tab này (tab ∩ dải ∩ clip), không chỉ
                // trong dải: tab hẹp hơn `close_side + gap` (vd. `tab_width(24, 24)`) có `close_rect` tràn sang tab
                // trước (Codex tabs-r4). Không co nút để giữ vùng bấm ≥ `min_target`. Vùng lưu là `close ∩ body`
                // nên nằm trong thân tab **chính xác** (không chỉ trong sai số của `inside`).
                let shown = closable
                    && (selected == Some(index) || hovered == Some(index))
                    && has_area(close)
                    && inside(close, body);
                Some(FrameTab {
                    index,
                    key: tab.key.clone(),
                    body,
                    close: shown.then(|| intersect(close, body)),
                    closable,
                })
            })
            .collect();
        let button = |rect: Rect, usable: bool| {
            (strip.buttons && usable && has_area(rect) && inside(rect, clip)).then_some(rect)
        };
        let prev = button(strip.prev_button(), strip.can_scroll_prev());
        let next = button(strip.next_button(), strip.can_scroll_next());
        let selected_revealed =
            selected.is_some_and(|s| (strip.reveal(s) - strip.scroll).abs() <= SCROLL_EPS);
        Self {
            tabs,
            prev,
            next,
            hovered,
            selected,
            selected_key: bar.selected_key().cloned(),
            selected_revealed,
            scroll_input,
            strip,
        }
    }

    /// Tab `index` nếu nó thuộc khung (giao dải tab).
    pub(crate) fn tab(&self, index: usize) -> Option<&FrameTab> {
        let first = self.tabs.first()?.index;
        self.tabs
            .get(index.checked_sub(first)?)
            .filter(|t| t.index == index)
    }

    /// Tab có phần thân thấy được chứa `p` (tab hover của khung kế tiếp, đích của nút giữa).
    pub(crate) fn tab_at(&self, p: Point) -> Option<&FrameTab> {
        self.tabs.iter().find(|t| t.body.contains(p))
    }

    /// Vùng bấm của khung tại `p`: nút cuộn đã vẽ, rồi nút đóng đã vẽ, rồi thân tab.
    pub(crate) fn hit(&self, p: Point) -> Option<TabHit> {
        if self.prev.is_some_and(|r| r.contains(p)) {
            return Some(TabHit::ScrollPrev);
        }
        if self.next.is_some_and(|r| r.contains(p)) {
            return Some(TabHit::ScrollNext);
        }
        if let Some(t) = self
            .tabs
            .iter()
            .find(|t| t.close.is_some_and(|c| c.contains(p)))
        {
            return Some(TabHit::Close(t.index));
        }
        self.tab_at(p).map(|t| TabHit::Tab(t.index))
    }

    /// Đích (loại vùng, **khoá** tab) của lần nhấn nút chính tại `p`.
    pub(crate) fn target_at(&self, p: Point) -> Option<TabTarget> {
        let key = |i: usize| self.tab(i).map(|t| t.key.clone());
        match self.hit(p)? {
            TabHit::Tab(i) => key(i).map(TabTarget::Tab),
            TabHit::Close(i) => key(i).map(TabTarget::Close),
            TabHit::ScrollPrev => Some(TabTarget::ScrollPrev),
            TabHit::ScrollNext => Some(TabTarget::ScrollNext),
        }
    }

    /// Khoá của tab **đóng được** có thân chứa `p` (đích của lần nhấn nút giữa).
    pub(crate) fn middle_target(&self, p: Point) -> Option<TabKey> {
        self.tab_at(p).filter(|t| t.closable).map(|t| t.key.clone())
    }

    /// Khung này còn vùng của đích `target` (cùng loại, cùng khoá, có diện tích) không. Không còn thì lần nhấn có đích
    /// đó bị huỷ khi khung được chốt.
    pub(crate) fn has(&self, target: &TabTarget) -> bool {
        match target {
            TabTarget::Tab(key) => self.tabs.iter().any(|t| t.key == *key && has_area(t.body)),
            TabTarget::Close(key) => self.tabs.iter().any(|t| t.key == *key && t.close.is_some()),
            TabTarget::ScrollPrev => self.prev.is_some(),
            TabTarget::ScrollNext => self.next.is_some(),
        }
    }

    /// Vùng của đích `target` (cùng loại, cùng khoá) chứa `p` trong khung này, nếu có: lần nhả tại `p` là cú nhấp vào
    /// vùng đó. Đích thân tab nhận cả chỗ của nút đóng của chính tab đó.
    pub(crate) fn release_at(&self, target: &TabTarget, p: Point) -> Option<TabHit> {
        match target {
            TabTarget::Tab(key) => self
                .tabs
                .iter()
                .find(|t| t.key == *key && t.body.contains(p))
                .map(|t| TabHit::Tab(t.index)),
            TabTarget::Close(key) => self
                .tabs
                .iter()
                .find(|t| t.key == *key && t.close.is_some_and(|c| c.contains(p)))
                .map(|t| TabHit::Close(t.index)),
            TabTarget::ScrollPrev => self
                .prev
                .filter(|r| r.contains(p))
                .map(|_| TabHit::ScrollPrev),
            TabTarget::ScrollNext => self
                .next
                .filter(|r| r.contains(p))
                .map(|_| TabHit::ScrollNext),
        }
    }
}

/// Các `TabFrame` của một lần vẽ, theo `WidgetId` của thanh (thường rất ít thanh: tra tuyến tính).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct TabFrames {
    frames: Vec<(WidgetId, TabFrame)>,
}

impl TabFrames {
    /// Khung của thanh `id` ở lần vẽ này (`None` nếu thanh không được vẽ: không có trong cây, vùng rỗng).
    pub(crate) fn get(&self, id: &WidgetId) -> Option<&TabFrame> {
        self.frames.iter().find(|(i, _)| i == id).map(|(_, f)| f)
    }

    pub(crate) fn push(&mut self, id: WidgetId, frame: TabFrame) {
        self.frames.push((id, frame));
    }
}

/// `a` nằm trọn trong `b` (sai số `SCROLL_EPS`), cả hai chiều.
fn inside(a: Rect, b: Rect) -> bool {
    a.origin.x >= b.origin.x - SCROLL_EPS
        && a.origin.y >= b.origin.y - SCROLL_EPS
        && a.origin.x + a.size.width <= b.origin.x + b.size.width + SCROLL_EPS
        && a.origin.y + a.size.height <= b.origin.y + b.size.height + SCROLL_EPS
}

/// Giao hai hình chữ nhật (rỗng nếu không giao).
fn intersect(a: Rect, b: Rect) -> Rect {
    let x0 = a.origin.x.max(b.origin.x);
    let y0 = a.origin.y.max(b.origin.y);
    let x1 = (a.origin.x + a.size.width).min(b.origin.x + b.size.width);
    let y1 = (a.origin.y + a.size.height).min(b.origin.y + b.size.height);
    Rect::new(
        Point::new(x0, y0),
        Size::new((x1 - x0).max(0.0), (y1 - y0).max(0.0)),
    )
}

/// Vùng clip hiệu lực: giao của clip của node (nếu có) với `region`.
fn clip_to(node_clip: Option<Rect>, region: Rect) -> Rect {
    node_clip.map_or(region, |c| intersect(c, region))
}

/// Vẽ `icon` vào `rect` (hình vuông). Dùng `Icon::paint_scaled` với số đo danh nghĩa để canh giữa.
pub(crate) fn paint_icon(painter: &mut Painter<'_>, icon: Icon, rect: Rect, color: Color) {
    let theme = painter.theme;
    let scale = painter.scale;
    let mut out = DisplayList::new();
    icon.paint_scaled(
        rect,
        color,
        theme,
        scale,
        &mut FixedAdvanceMeasure::new(0.5),
        &mut out,
    );
    for primitive in out.iter() {
        match primitive {
            Primitive::Rect(r) => painter.rect(*r),
            Primitive::Text(t) => painter.text(t.clone()),
            _ => {}
        }
    }
}

/// Vẽ một glyph chữ canh giữa hình vuông cạnh `side` ở giữa `bounds` (cùng cách canh của `Icon`).
fn paint_glyph(painter: &mut Painter<'_>, glyph: &str, bounds: Rect, side: f32, color: Color) {
    let theme = painter.theme;
    let size = side * GLYPH_RATIO;
    let style = TextStyle::new(size).family(theme.typography.family);
    let measured = nominal(glyph, &style);
    let cx = bounds.origin.x + bounds.size.width / 2.0;
    let cy = bounds.origin.y + bounds.size.height / 2.0;
    let origin = Point::new(
        painter.snap(cx - measured.width / 2.0),
        painter.snap(cy - measured.height / 2.0),
    );
    painter.text(TextPrimitive::new(origin, glyph, color, style));
}

/// Vẽ thanh tab của `ctx.node` theo khung `frame` (`TabFrame::compute` từ chính node này): lớp hover, nút đóng và
/// nút cuộn được vẽ **đúng** theo các cờ của `frame`, nên cái được vẽ và cái bấm được là một.
pub(crate) fn paint<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    bar: &TabBar<Msg>,
    frame: &TabFrame,
) {
    let theme = painter.theme;
    let colors = &theme.colors;
    let disabled = ctx.style.disabled;
    let rect = ctx.node.rect;
    if !has_area(rect) {
        return;
    }
    let fade = |p: &Painter<'_>, c: Color| p.fade(c, disabled);
    let fill = fade(painter, colors.surface_variant);
    painter.rect(RectPrimitive::new(rect, fill));

    let strip = &frame.strip;
    let selected = frame.selected;
    let indicator = INDICATOR_DP;

    // Lượt 1: nền, vạch dưới, huy hiệu, nút đóng; cắt theo dải tab. `frame.tabs` là `visible_range()`.
    let strip_clip = clip_to(ctx.node.clip, strip.strip_rect());
    painter.set_clip(Some(strip_clip));
    for shown in &frame.tabs {
        let index = shown.index;
        let Some(tab) = bar.tabs.get(index) else {
            break;
        };
        let tab_rect = strip.tab_rect(index);
        let is_selected = selected == Some(index);
        let is_hovered = frame.hovered == Some(index);
        if is_selected {
            let surface = fade(painter, colors.surface);
            painter.rect(RectPrimitive::new(tab_rect, surface));
            let top = painter.snap(tab_rect.origin.y + tab_rect.size.height - indicator);
            let line = Rect::new(
                Point::new(tab_rect.origin.x, top),
                Size::new(
                    tab_rect.size.width,
                    (tab_rect.origin.y + tab_rect.size.height - top).max(0.0),
                ),
            );
            let primary = fade(painter, colors.primary);
            painter.rect(RectPrimitive::new(line, primary));
        } else if is_hovered && !disabled {
            painter.rect(RectPrimitive::new(
                tab_rect,
                scale_alpha(colors.on_surface, colors.state_layers.hover),
            ));
        }
        let slots = strip.slots(index, tab);
        if let (Some(status), Some(icon_rect)) = (&tab.status, slots.icon) {
            // Huy hiệu cắt theo vùng huy hiệu của chính tab (∩ dải tab ∩ clip tổ tiên); không có chỗ thì không vẽ.
            let region = clip_to(ctx.node.clip, intersect(strip.strip_rect(), slots.badge));
            if has_area(region) {
                painter.set_clip(Some(region));
                let color = fade(painter, colors.role(status.color));
                paint_icon(painter, status.icon, icon_rect, color);
                if let (Some(text), Some(origin)) = (&status.text, slots.badge_text) {
                    painter.text(TextPrimitive::new(origin, text.as_str(), color, strip.text));
                }
                painter.set_clip(Some(strip_clip));
            }
        }
        // Nút đóng: đúng khi khung có nó (`FrameTab::close`), cũng là vùng bấm của nó.
        if let Some(close) = shown.close {
            let color = fade(painter, colors.on_surface);
            let side = strip.icon.min(close.size.width).min(close.size.height);
            let center = Point::new(
                close.origin.x + close.size.width / 2.0,
                close.origin.y + close.size.height / 2.0,
            );
            let glyph_box = Rect::new(
                Point::new(
                    painter.snap(center.x - side / 2.0),
                    painter.snap(center.y - side / 2.0),
                ),
                Size::new(side, side),
            );
            paint_icon(painter, Icon::Close, glyph_box, color);
        }
    }

    // Lượt 2: nhãn, mỗi nhãn cắt theo vùng nhãn của tab (không có "…": xem tài liệu module).
    for index in frame.tabs.iter().map(|t| t.index) {
        let Some(tab) = bar.tabs.get(index) else {
            break;
        };
        let slots = strip.slots(index, tab);
        let region = clip_to(ctx.node.clip, intersect(strip.strip_rect(), slots.label));
        if !has_area(region) || tab.label.is_empty() {
            continue;
        }
        let tab_rect = strip.tab_rect(index);
        let measured = nominal(&tab.label, &strip.text);
        let color = fade(
            painter,
            if selected == Some(index) {
                colors.on_surface
            } else {
                colors.text_secondary
            },
        );
        let origin = Point::new(
            slots.label.origin.x,
            painter.snap(tab_rect.origin.y + (tab_rect.size.height - measured.height) / 2.0),
        );
        painter.set_clip(Some(region));
        painter.text(TextPrimitive::new(
            origin,
            tab.label.as_str(),
            color,
            strip.text,
        ));
    }

    // Lượt 3: nút cuộn, đúng các nút của khung (nút không dùng được hay bị clip cắt thì không vẽ, không bấm được).
    painter.set_clip(ctx.node.clip);
    let color = fade(painter, colors.text_secondary);
    let side = strip.icon;
    if let Some(prev) = frame.prev {
        paint_glyph(painter, PREV_GLYPH, prev, side, color);
    }
    if let Some(next) = frame.next {
        let next_glyph = Icon::ChevronRight.glyph().unwrap_or(NEXT_GLYPH_FALLBACK);
        paint_glyph(painter, next_glyph, next, side, color);
    }
}

#[cfg(test)]
mod frame_tests;

#[cfg(test)]
mod model_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::{Element, ElementKind};
    use crate::layouts::{LayoutInput, layout};
    use crate::paint::PaintInput;
    use crate::runtime::UiRuntime;
    use crate::themes::Theme;

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Select(usize),
        Close(usize),
    }

    fn bar(n: usize) -> TabBar<Msg> {
        TabBar::new(
            (0..n)
                .map(|i| {
                    Tab::new(format!("t{i}"), format!("Tab {i}"), Msg::Select(i))
                        .closable(Msg::Close(i))
                })
                .collect(),
        )
    }

    fn rect(w: f32) -> Rect {
        Rect::new(Point::new(0.0, 0.0), Size::new(w, 36.0))
    }

    /// Số primitive (đi vào cả nhóm clip).
    fn primitives(list: &DisplayList) -> usize {
        list.iter()
            .map(|p| match p {
                Primitive::Clip(group) => primitives(group.content()),
                _ => 1,
            })
            .sum()
    }

    #[test]
    fn tab_width_grows_to_max_and_shrinks_to_min_before_overflow() {
        let theme = Theme::light();
        let wide = TabStrip::compute(rect(1000.0), 3, 96.0, 220.0, 0.0, &theme, 1.0);
        assert!(!wide.overflow());
        assert_eq!(wide.tab_width(), 220.0);
        let tight = TabStrip::compute(rect(300.0), 3, 96.0, 220.0, 0.0, &theme, 1.0);
        assert!(!tight.overflow());
        assert_eq!(tight.tab_width(), 100.0);
        let over = TabStrip::compute(rect(300.0), 4, 96.0, 220.0, 0.0, &theme, 1.0);
        assert!(over.overflow());
        assert_eq!(over.tab_width(), 96.0);
    }

    #[test]
    fn hostile_inputs_never_panic() {
        let theme = Theme::light();
        let nan = f32::NAN;
        let inf = f32::INFINITY;
        for count in [0usize, 1, 5] {
            for w in [nan, inf, -5.0, 0.0, 10.0] {
                for (lo, hi) in [(nan, nan), (inf, -inf), (0.0, 0.0), (-1.0, 1.0)] {
                    for scroll in [nan, inf, -inf, 1e30] {
                        let strip = TabStrip::compute(rect(w), count, lo, hi, scroll, &theme, nan);
                        let _ = strip.visible_range();
                        for index in [count, usize::MAX] {
                            assert_eq!(strip.tab_rect(index).size, Size::new(0.0, 0.0));
                            assert_eq!(strip.close_rect(index).size, Size::new(0.0, 0.0));
                            let _ = strip.reveal(index);
                        }
                        assert!(strip.scroll().is_finite() && strip.max_scroll().is_finite());
                        let b = bar(count);
                        let _ = b.hit_test(&strip, Point::new(nan, nan), Some(usize::MAX));
                        let _ = b.close_visible(&strip, usize::MAX, Some(usize::MAX));
                    }
                }
            }
        }
    }

    #[test]
    fn huge_tab_counts_and_widths_keep_the_scroll_finite() {
        let theme = Theme::light();
        let strip = TabStrip::compute(
            rect(600.0),
            usize::MAX,
            1.0e38,
            1.0e38,
            f32::INFINITY,
            &theme,
            1.0,
        );
        assert!(strip.overflow());
        assert_eq!(strip.max_scroll(), f32::MAX);
        assert_eq!(strip.scroll(), f32::MAX, "+∞ kẹp theo hướng về cuối");
        // Không panic (toạ độ có thể không hữu hạn ở cỡ này).
        let _ = strip.tab_rect(usize::MAX - 1);
        let _ = strip.close_rect(usize::MAX - 1);
        let _ = strip.visible_range();
    }

    #[test]
    fn hovered_unselected_tab_shows_its_close_button_and_keeps_aa_contrast() {
        for theme in [Theme::light(), Theme::dark()] {
            let root: Element<Msg> = Element::column(vec![Element::tab_bar(bar(3).selected("t0"))]);
            let mut runtime = UiRuntime::new();
            runtime.reconcile(&root).unwrap();
            let tree = layout(
                &root,
                &LayoutInput::new(Size::new(600.0, 100.0), 1.0, &theme),
                &mut FixedAdvanceMeasure::new(0.5),
                &runtime,
            )
            .unwrap();
            let node = &tree.nodes()[1];
            let input = PaintInput::new(&theme, 1.0);
            let ElementKind::TabBar(tab_bar) = root.children()[0].kind() else {
                panic!("không phải TabBar");
            };
            let count = |hovered: Option<usize>| {
                let mut painter = Painter::new(input.theme, input.scale_factor);
                let ctx = NodeCtx {
                    node,
                    style: root.children()[0].style_props(),
                    padding: crate::layouts::Insets::ZERO,
                    hovered: false,
                    pressed: false,
                    backdrop: crate::components::SurfaceRole::Background,
                };
                painter.set_clip(node.clip);
                let frame =
                    TabFrame::compute(tab_bar, node.rect, node.clip, 0.0, hovered, &theme, 1.0);
                paint(&mut painter, &ctx, tab_bar, &frame);
                painter.finish().unwrap()
            };
            let plain = count(None);
            let hover = count(Some(1));
            assert_eq!(
                primitives(&hover),
                primitives(&plain) + 2,
                "hover thêm đúng lớp trạng thái và nút đóng"
            );
            let issues = crate::styles::audit_text_contrast(&hover, theme.colors.background);
            assert!(issues.is_empty(), "{issues:?}");
        }
    }
}
