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
//!   cao bằng thanh) nằm ở hai đầu, vùng giữa là dải tab. Độ lệch cuộn là `WidgetState::scroll_offset` của
//!   node (dp, ngang), luôn được kẹp vào `[0, max_scroll]` khi dùng.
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
//! | huy hiệu trạng thái | icon (`StatusBadge::icon`) và chữ ngắn (nếu có) cùng màu `StatusBadge::color` |
//! | nút đóng | `Icon::Close`, chỉ hiện ở tab đang chọn hoặc đang hover; vùng bấm ≥ 24×24 dp |
//! | nút cuộn | glyph ◂ / ▸ `text_secondary`; nút ở đầu không cuộn thêm được thì **không vẽ** và không bấm được |
//!
//! Nhãn không có dấu "…": paint không có số đo chữ, nên nhãn dài bị **cắt** theo vùng nhãn của tab (clip).
//! Vị trí dọc của chữ và độ rộng của huy hiệu dựa trên số đo danh nghĩa (`FixedAdvanceMeasure` 0,5 em, cao
//! 1,25 em), có thể lệch khoảng 1 dp so với chữ thật; chính xác hơn khi `PaintInput` mang `TextMeasure` thật.
//!
//! # Sự kiện (logic thuần, chờ ghép vào U6)
//!
//! `dispatch.rs` còn là khung rỗng (U6, PR #21, chưa merge), nên module này **không** phụ thuộc mã U6. Logic
//! sự kiện là các hàm thuần trên [`TabBar`]: [`TabBar::hit_test`], [`TabBar::click`], [`TabBar::key`],
//! [`TabBar::wheel`]; kết quả là [`TabResponse`]. Điểm ghép khi U6 merge được liệt kê ở `changes/U-TABS.md`.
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
use crate::layouts::{FixedAdvanceMeasure, Length, TextMeasure, snap_to_pixel};
use crate::paint::{NodeCtx, Painter, has_area, scale_alpha};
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

/// Experimental: Huy hiệu trạng thái của một tab: hình biểu tượng, chữ ngắn tuỳ chọn và tên đọc được.
///
/// Trạng thái không bao giờ chỉ là màu (WCAG 1.4.1): luôn có icon, và `label` là tên cho trình đọc màn hình
/// (paint chưa đọc `label`; app nên chọn các icon trạng thái khác nhau cho các trạng thái khác nhau).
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
    /// Tên đọc được của trạng thái.
    pub label: String,
}

impl StatusBadge {
    /// Experimental: Huy hiệu `icon` màu `color` có tên đọc được `label`, chưa có chữ ngắn.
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
    pub(crate) min_width: f32,
    pub(crate) max_width: f32,
}

impl<Msg> TabBar<Msg> {
    /// Experimental: Thanh có `tabs`, chưa chọn tab nào, bề rộng tab 96 đến 220 dp.
    pub fn new(tabs: Vec<Tab<Msg>>) -> Self {
        Self {
            tabs,
            selected: None,
            min_width: DEFAULT_MIN_WIDTH,
            max_width: DEFAULT_MAX_WIDTH,
        }
    }

    /// Experimental: Chọn tab có khoá `key` (khoá không khớp tab nào thì không tab nào được chọn).
    #[must_use]
    pub fn selected(mut self, key: impl Into<TabKey>) -> Self {
        self.selected = Some(key.into());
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

    /// Experimental: Khoá của tab được chọn, nếu có.
    pub fn selected_key(&self) -> Option<&TabKey> {
        self.selected.as_ref()
    }

    /// Experimental: Chỉ số của tab được chọn (tab đầu có khoá khớp), `None` nếu không có.
    pub fn selected_index(&self) -> Option<usize> {
        let key = self.selected.as_ref()?;
        self.tabs.iter().position(|t| &t.key == key)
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
    /// trống, hoặc ở nút cuộn không dùng được.
    pub fn hit_test(&self, strip: &TabStrip, position: Point) -> Option<TabHit> {
        if !strip.bar.contains(position) {
            return None;
        }
        if strip.overflow {
            if strip.prev_button().contains(position) {
                return strip.can_scroll_prev().then_some(TabHit::ScrollPrev);
            }
            if strip.next_button().contains(position) {
                return strip.can_scroll_next().then_some(TabHit::ScrollNext);
            }
        }
        if !strip.strip.contains(position) || strip.tab_width <= 0.0 || strip.count == 0 {
            return None;
        }
        let guess = ((position.x - strip.strip.origin.x + strip.scroll) / strip.tab_width).floor();
        let guess = if guess.is_finite() && guess >= 0.0 {
            (guess as usize).min(strip.count - 1)
        } else {
            0
        };
        // Cạnh tab đã snap có thể lệch khỏi phép chia thuần tới 1 pixel: xét cả hai lân cận.
        let index = [Some(guess), guess.checked_sub(1), guess.checked_add(1)]
            .into_iter()
            .flatten()
            .filter(|&i| i < strip.count)
            .find(|&i| strip.tab_rect(i).contains(position))?;
        let closable = self.tabs.get(index).is_some_and(|t| t.on_close.is_some());
        if closable && strip.close_rect(index).contains(position) {
            Some(TabHit::Close(index))
        } else {
            Some(TabHit::Tab(index))
        }
    }

    /// Experimental: Một cú nhấp hoàn chỉnh (nhấn rồi nhả tại cùng vị trí) bằng `button` tại `position`.
    ///
    /// - Nút chính: thân tab → chọn; nút đóng → đóng (không chọn); nút cuộn → cuộn một tab.
    /// - Nút giữa: đóng tab dưới con trỏ nếu đóng được (kể cả khi trỏ vào nút đóng).
    /// - Nút khác: không xử lý.
    pub fn click(
        &self,
        strip: &TabStrip,
        position: Point,
        button: PointerButton,
    ) -> TabResponse<Msg> {
        let Some(hit) = self.hit_test(strip, position) else {
            return TabResponse::Ignored;
        };
        match (button, hit) {
            (PointerButton::Primary, TabHit::Tab(index)) => self.select(index),
            (PointerButton::Primary, TabHit::Close(index))
            | (PointerButton::Middle, TabHit::Close(index) | TabHit::Tab(index)) => {
                self.close(index)
            }
            (PointerButton::Primary, TabHit::ScrollPrev) => {
                scroll_to(strip, strip.scroll - strip.tab_width)
            }
            (PointerButton::Primary, TabHit::ScrollNext) => {
                scroll_to(strip, strip.scroll + strip.tab_width)
            }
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
        scroll_to(strip, strip.scroll + amount * unit)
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

/// `Scroll(offset)` với `offset` kẹp vào `[0, max_scroll]`; `Ignored` nếu không đổi.
fn scroll_to<Msg>(strip: &TabStrip, wanted: f32) -> TabResponse<Msg> {
    let next = strip.clamp_scroll(wanted);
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
fn nominal(text: &str, style: &TextStyle) -> Size {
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
    pub(crate) label: Rect,
    pub(crate) close: Option<Rect>,
}

impl TabStrip {
    /// Experimental: Tính hình học cho `count` tab trong `bar` (hình chữ nhật của node, dp), bề rộng tab trong
    /// `[min_width, max_width]` và độ lệch cuộn `scroll_offset` (được kẹp). Không panic với đầu vào bất kỳ.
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
        let (strip, tab_width, max_scroll) = if count == 0 {
            (bar, 0.0, 0.0)
        } else if overflow {
            let strip_w = (width - 2.0 * min_target).max(0.0);
            let strip = Rect::new(
                Point::new(bar.origin.x + min_target.min(width), bar.origin.y),
                Size::new(strip_w, bar.size.height),
            );
            (strip, min_w, (count as f32 * min_w - strip_w).max(0.0))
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

    /// Experimental: Số tab.
    pub fn count(&self) -> usize {
        self.count
    }

    /// Experimental: Kẹp `offset` vào `[0, max_scroll]` (không hữu hạn thành 0).
    pub fn clamp_scroll(&self, offset: f32) -> f32 {
        finite(offset).max(0.0).min(self.max_scroll)
    }

    /// Experimental: Cuộn sang trái được không.
    pub fn can_scroll_prev(&self) -> bool {
        self.overflow && self.scroll > SCROLL_EPS
    }

    /// Experimental: Cuộn sang phải được không.
    pub fn can_scroll_next(&self) -> bool {
        self.overflow && self.scroll < self.max_scroll - SCROLL_EPS
    }

    /// Experimental: Nút ◂ (chỉ có nghĩa khi [`overflow`](Self::overflow)).
    pub fn prev_button(&self) -> Rect {
        Rect::new(
            self.bar.origin,
            Size::new(
                self.button_width.min(self.bar.size.width),
                self.bar.size.height,
            ),
        )
    }

    /// Experimental: Nút ▸ (chỉ có nghĩa khi [`overflow`](Self::overflow)).
    pub fn next_button(&self) -> Rect {
        let w = self.button_width.min(self.bar.size.width);
        Rect::new(
            Point::new(
                self.bar.origin.x + self.bar.size.width - w,
                self.bar.origin.y,
            ),
            Size::new(w, self.bar.size.height),
        )
    }

    fn snap(&self, v: f32) -> f32 {
        snap_to_pixel(v, self.scale)
    }

    /// Experimental: Hình chữ nhật của tab `index` (có thể nằm ngoài dải tab khi đang cuộn: người vẽ phải clip
    /// theo [`strip_rect`](Self::strip_rect)).
    pub fn tab_rect(&self, index: usize) -> Rect {
        let left = self.strip.origin.x + index as f32 * self.tab_width - self.scroll;
        let right = self.strip.origin.x + (index + 1) as f32 * self.tab_width - self.scroll;
        let (x0, x1) = (self.snap(left), self.snap(right));
        Rect::new(
            Point::new(x0, self.bar.origin.y),
            Size::new((x1 - x0).max(0.0), self.bar.size.height),
        )
    }

    /// Experimental: Nút đóng của tab `index`: hình vuông cạnh `controls.tab_close_size` (không nhỏ hơn
    /// `min_target`), sát mép phải tab, căn giữa theo chiều dọc.
    pub fn close_rect(&self, index: usize) -> Rect {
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

    /// Experimental: Độ lệch cuộn nhỏ nhất đưa tab `index` vào trọn dải tab (giữ nguyên nếu đã thấy). Gọi
    /// sau khi chọn tab bằng bàn phím hoặc khi app đổi tab chọn.
    pub fn reveal(&self, index: usize) -> f32 {
        if !self.overflow || index >= self.count {
            return self.scroll;
        }
        let left = index as f32 * self.tab_width;
        let right = left + self.tab_width;
        let view = self.strip.size.width;
        let wanted = if left < self.scroll {
            left
        } else if right > self.scroll + view {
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
        TabSlots {
            icon,
            badge_text,
            label,
            close,
        }
    }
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
fn paint_icon(painter: &mut Painter<'_>, icon: Icon, rect: Rect, color: Color) {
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

/// Vẽ thanh tab của `ctx.node`. `scroll_offset` là `WidgetState::scroll_offset` của node; `hovered` là tab đang
/// được con trỏ trỏ vào (`None` cho tới khi U6 ghép: xem `changes/U-TABS.md`).
pub(crate) fn paint<Msg>(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    bar: &TabBar<Msg>,
    scroll_offset: f32,
    hovered: Option<usize>,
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

    let strip = bar.strip(rect, scroll_offset, theme, painter.scale);
    let selected = bar.selected_index();
    let visible = strip.visible_range();
    let indicator = INDICATOR_DP;

    // Lượt 1: nền, vạch dưới, huy hiệu, nút đóng; cắt theo dải tab.
    painter.set_clip(Some(clip_to(ctx.node.clip, strip.strip_rect())));
    for index in visible.clone() {
        let Some(tab) = bar.tabs.get(index) else {
            break;
        };
        let tab_rect = strip.tab_rect(index);
        let is_selected = selected == Some(index);
        let is_hovered = hovered == Some(index);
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
            let color = fade(painter, colors.role(status.color));
            paint_icon(painter, status.icon, icon_rect, color);
            if let (Some(text), Some(origin)) = (&status.text, slots.badge_text) {
                painter.text(TextPrimitive::new(origin, text.as_str(), color, strip.text));
            }
        }
        if let Some(close) = slots.close
            && (is_selected || is_hovered)
        {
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
    for index in visible {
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

    // Lượt 3: nút cuộn (nút không dùng được thì không vẽ).
    painter.set_clip(ctx.node.clip);
    if strip.overflow() {
        let color = fade(painter, colors.text_secondary);
        let side = strip.icon;
        let next_glyph = Icon::ChevronRight.glyph().unwrap_or(NEXT_GLYPH_FALLBACK);
        if strip.can_scroll_prev() {
            paint_glyph(painter, PREV_GLYPH, strip.prev_button(), side, color);
        }
        if strip.can_scroll_next() {
            paint_glyph(painter, next_glyph, strip.next_button(), side, color);
        }
    }
}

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
                        let _ = strip.tab_rect(count);
                        let _ = strip.close_rect(count);
                        let _ = strip.reveal(count);
                        let b = bar(count);
                        let _ = b.hit_test(&strip, Point::new(nan, nan));
                    }
                }
            }
        }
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
                paint(&mut painter, &ctx, tab_bar, 0.0, hovered);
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
