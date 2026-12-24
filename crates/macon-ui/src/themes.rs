//! Theme Light/Dark (experimental): bộ token màu, bo góc, khoảng cách, chữ, chuyển động.
//!
//! Mọi kích thước theo dp (đơn vị logic của engine); thời gian theo `Duration`. Màu dùng
//! `macon_ui::engine::geometry::Color` (sRGB, đục; riêng `scrim` có alpha). Cặp chữ/nền đạt WCAG 2.2 AA
//! (chữ ≥ 4,5; thành phần giao diện ≥ 3,0) và được test bằng [`ColorTokens::contrast_checks`].
//!
//! # Đối chiếu tên token với Material 3 và W3C DTCG
//!
//! | Token | Vai trò Material 3 | Ghi chú |
//! |---|---|---|
//! | `background` | `background` | nền cửa sổ |
//! | `surface` | `surface` | nền panel/thẻ |
//! | `surface_variant` | `surfaceContainerHigh` | thanh tab, thanh bên, hàng hover |
//! | `on_background`, `on_surface` | `onBackground`, `onSurface` | chữ chính |
//! | `text_secondary` | `onSurfaceVariant` | chữ phụ |
//! | `primary`, `on_primary` | `primary`, `onPrimary` | nhấn, nút chính |
//! | `error`, `on_error` | `error`, `onError` | lỗi |
//! | `success`, `warning` | (mở rộng, không có trong M3) | trạng thái |
//! | `outline` | `outline` | viền có nghĩa, ≥ 3:1 (WCAG 1.4.11) |
//! | `border` | `outlineVariant` | **chỉ trang trí**, dưới 3:1, không bao giờ là tín hiệu duy nhất |
//! | `focus_ring` | (theo `primary`) | vòng focus, ≥ 3:1 trên mọi nền nó nằm |
//! | `selection` | `secondaryContainer` | nền vùng chọn chữ |
//! | `scrim` | `scrim` | nền mờ của lớp phủ (modal), có alpha |
//!
//! Tên theo DTCG là đường dẫn `color.<token>` (ví dụ `color.surface-variant`); tên Rust giữ `snake_case`.
//! Kích thước (`ControlTokens`) tương ứng nhóm `dimension.*`, chữ tương ứng `typography.*`.

use crate::engine::geometry::Color;
use crate::engine::text::{FontFamily, TextStyle};
use crate::styles::{WCAG_AA_NON_TEXT, WCAG_AA_NORMAL_TEXT, contrast_ratio, hex};
use crate::themes::roles::TextRole;
use std::time::Duration;

pub(crate) mod roles;

/// Experimental: Chế độ sáng/tối của theme.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ThemeMode {
    /// Nền sáng, chữ tối.
    Light,
    /// Nền tối, chữ sáng.
    Dark,
}

/// Experimental: Độ đục (alpha) của lớp trạng thái phủ lên widget.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct StateLayers {
    /// Khi con trỏ ở trên widget.
    pub hover: f32,
    /// Khi đang nhấn.
    pub pressed: f32,
    /// Khi vô hiệu (áp cho cả widget).
    pub disabled: f32,
}

impl StateLayers {
    /// Experimental: Dựng từ ba alpha (hover, pressed, disabled).
    pub const fn new(hover: f32, pressed: f32, disabled: f32) -> Self {
        Self {
            hover,
            pressed,
            disabled,
        }
    }
}

/// Experimental: Token màu (đều đục).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ColorTokens {
    /// Nền cửa sổ.
    pub background: Color,
    /// Nền panel/thẻ.
    pub surface: Color,
    /// Chữ trên `background`.
    pub on_background: Color,
    /// Chữ trên `surface`.
    pub on_surface: Color,
    /// Chữ phụ (chú thích, placeholder) trên `background`/`surface`.
    pub text_secondary: Color,
    /// Màu nhấn (nút chính, liên kết).
    pub primary: Color,
    /// Chữ trên `primary`.
    pub on_primary: Color,
    /// Màu lỗi.
    pub error: Color,
    /// Chữ trên `error`.
    pub on_error: Color,
    /// Viền/đường kẻ **chỉ để trang trí** (dưới 3:1, vai trò `outlineVariant` của Material 3). Không dùng làm
    /// tín hiệu duy nhất của một trạng thái hay ranh giới điều khiển: dùng [`ColorTokens::outline`].
    pub border: Color,
    /// Vòng focus bàn phím.
    pub focus_ring: Color,
    /// Alpha lớp trạng thái.
    pub state_layers: StateLayers,
    /// Nền phụ cao hơn `surface` một bậc (thanh tab, thanh bên, hàng hover).
    pub surface_variant: Color,
    /// Màu trạng thái thành công (chữ/biểu tượng, ≥ 4,5:1 trên ba nền).
    pub success: Color,
    /// Màu trạng thái cảnh báo (chữ/biểu tượng, ≥ 4,5:1 trên ba nền).
    pub warning: Color,
    /// Viền có nghĩa (ô nhập, nút phụ, vạch chia): ≥ 3:1 với ba nền (WCAG 1.4.11).
    pub outline: Color,
    /// Nền vùng chọn; `on_surface` trên nó đạt ≥ 4,5:1.
    pub selection: Color,
    /// Nền mờ của lớp phủ (modal). Có alpha (đen), khác mọi token còn lại.
    pub scrim: Color,
}

/// Experimental: Tên vai trò màu dùng với [`ColorTokens::role`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ColorRole {
    /// `background`.
    Background,
    /// `surface`.
    Surface,
    /// `surface_variant`.
    SurfaceVariant,
    /// `on_background`. Hai trường `on_background` và `on_surface` độc lập; theme dựng sẵn đặt chúng bằng nhau
    /// nhưng theme tuỳ biến thì không bắt buộc.
    OnBackground,
    /// `on_surface`.
    OnSurface,
    /// `text_secondary`.
    TextSecondary,
    /// `primary`.
    Primary,
    /// `on_primary`.
    OnPrimary,
    /// `error`.
    Error,
    /// `on_error`.
    OnError,
    /// `success`.
    Success,
    /// `warning`.
    Warning,
    /// `outline`.
    Outline,
    /// `border` (chỉ trang trí).
    Border,
    /// `focus_ring`.
    FocusRing,
    /// `selection`.
    Selection,
    /// `scrim` (có alpha).
    Scrim,
}

/// Experimental: Một cặp màu phải đạt tương phản tối thiểu (xem [`ColorTokens::contrast_checks`]).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ContrastCheck {
    /// Tên cặp, dạng `"<fg>/<bg>"`; tiền tố `"icon:"` cho thành phần giao diện dùng token chữ làm biểu tượng.
    pub name: &'static str,
    /// Màu trước (chữ, biểu tượng, viền).
    pub fg: Color,
    /// Màu nền.
    pub bg: Color,
    /// Tỉ lệ tối thiểu: [`WCAG_AA_NORMAL_TEXT`] cho chữ, [`WCAG_AA_NON_TEXT`] cho thành phần giao diện.
    pub min: f32,
}

impl ContrastCheck {
    /// Experimental: Dựng từ tên, màu trước, màu nền và ngưỡng (struct là `#[non_exhaustive]`).
    pub const fn new(name: &'static str, fg: Color, bg: Color, min: f32) -> Self {
        Self { name, fg, bg, min }
    }

    /// Experimental: Tỉ lệ tương phản đo được của cặp này.
    pub fn ratio(&self) -> f32 {
        contrast_ratio(self.fg, self.bg)
    }

    /// Experimental: Cặp đạt ngưỡng `min` chưa.
    pub fn passes(&self) -> bool {
        self.ratio() >= self.min
    }
}

impl ColorTokens {
    /// Experimental: Các cặp (tên, chữ, nền) phải đạt tương phản chữ WCAG AA.
    pub fn text_pairs(&self) -> [(&'static str, Color, Color); 7] {
        [
            (
                "on_background/background",
                self.on_background,
                self.background,
            ),
            ("on_surface/surface", self.on_surface, self.surface),
            ("text_secondary/surface", self.text_secondary, self.surface),
            (
                "text_secondary/background",
                self.text_secondary,
                self.background,
            ),
            ("on_primary/primary", self.on_primary, self.primary),
            ("primary/surface", self.primary, self.surface),
            ("on_error/error", self.on_error, self.error),
        ]
    }

    /// Experimental: Mọi token màu kèm tên (không gồm `state_layers`).
    pub fn all(&self) -> [(&'static str, Color); 11] {
        [
            ("background", self.background),
            ("surface", self.surface),
            ("on_background", self.on_background),
            ("on_surface", self.on_surface),
            ("text_secondary", self.text_secondary),
            ("primary", self.primary),
            ("on_primary", self.on_primary),
            ("error", self.error),
            ("on_error", self.on_error),
            ("border", self.border),
            ("focus_ring", self.focus_ring),
        ]
    }

    /// Experimental: Mọi token màu kèm tên, gồm cả token thêm sau (`surface_variant`, `success`, `warning`,
    /// `outline`, `selection`, `scrim`). Khác `all()` (mảng cố định, giữ nguyên để không phá API): danh sách này
    /// sẽ còn dài ra. `scrim` là token duy nhất có alpha. Không gồm `state_layers`.
    pub fn named(&self) -> Vec<(&'static str, Color)> {
        let mut v = self.all().to_vec();
        v.extend([
            ("surface_variant", self.surface_variant),
            ("success", self.success),
            ("warning", self.warning),
            ("outline", self.outline),
            ("selection", self.selection),
            ("scrim", self.scrim),
        ]);
        v
    }

    /// Experimental: Màu của một vai trò.
    pub fn role(&self, role: ColorRole) -> Color {
        match role {
            ColorRole::Background => self.background,
            ColorRole::Surface => self.surface,
            ColorRole::SurfaceVariant => self.surface_variant,
            ColorRole::OnBackground => self.on_background,
            ColorRole::OnSurface => self.on_surface,
            ColorRole::TextSecondary => self.text_secondary,
            ColorRole::Primary => self.primary,
            ColorRole::OnPrimary => self.on_primary,
            ColorRole::Error => self.error,
            ColorRole::OnError => self.on_error,
            ColorRole::Success => self.success,
            ColorRole::Warning => self.warning,
            ColorRole::Outline => self.outline,
            ColorRole::Border => self.border,
            ColorRole::FocusRing => self.focus_ring,
            ColorRole::Selection => self.selection,
            ColorRole::Scrim => self.scrim,
        }
    }

    /// Experimental: Mọi cặp màu phải đạt tương phản, kể cả token thêm sau (chữ ≥ 4,5; thành phần giao diện
    /// ≥ 3,0 theo WCAG 2.2 AA).
    ///
    /// - Chữ: `on_surface`, `on_background`, `text_secondary`, `primary`, `success`, `warning`, `error` trên
    ///   `background`, `surface`, `surface_variant`; `on_primary` trên `primary`; `on_error` trên `error`;
    ///   `on_surface`/`on_background` trên `selection`.
    /// - Thành phần giao diện (tên có tiền tố `icon:` nếu là token chữ dùng làm biểu tượng): `outline` và
    ///   `focus_ring` trên ba nền; `focus_ring` trên `selection`; `primary`, `success`, `warning`, `error`
    ///   làm biểu tượng trên ba nền.
    ///
    /// `border` (chỉ trang trí) và `scrim` cố ý không có trong danh sách.
    pub fn contrast_checks(&self) -> Vec<ContrastCheck> {
        /// Một cặp `self.$fg` trên `self.$bg`; tên ghép lúc biên dịch từ tên trường.
        macro_rules! pair {
            ($s:ident, $label:literal, $fg:ident, $bg:ident, $min:expr) => {
                ContrastCheck::new(
                    concat!($label, stringify!($fg), "/", stringify!($bg)),
                    $s.$fg,
                    $s.$bg,
                    $min,
                )
            };
        }
        /// Cùng một `fg` trên ba nền.
        macro_rules! on_grounds {
            ($v:ident, $s:ident, $label:literal, $fg:ident, $min:expr) => {
                $v.extend([
                    pair!($s, $label, $fg, background, $min),
                    pair!($s, $label, $fg, surface, $min),
                    pair!($s, $label, $fg, surface_variant, $min),
                ]);
            };
        }
        let s = self;
        let mut v = Vec::with_capacity(48);
        on_grounds!(v, s, "", on_surface, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", on_background, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", text_secondary, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", primary, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", success, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", warning, WCAG_AA_NORMAL_TEXT);
        on_grounds!(v, s, "", error, WCAG_AA_NORMAL_TEXT);
        v.push(pair!(s, "", on_primary, primary, WCAG_AA_NORMAL_TEXT));
        v.push(pair!(s, "", on_error, error, WCAG_AA_NORMAL_TEXT));
        v.push(pair!(s, "", on_surface, selection, WCAG_AA_NORMAL_TEXT));
        v.push(pair!(s, "", on_background, selection, WCAG_AA_NORMAL_TEXT));
        on_grounds!(v, s, "icon:", primary, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "icon:", success, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "icon:", warning, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "icon:", error, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "", outline, WCAG_AA_NON_TEXT);
        on_grounds!(v, s, "", focus_ring, WCAG_AA_NON_TEXT);
        v.push(pair!(s, "", focus_ring, selection, WCAG_AA_NON_TEXT));
        v
    }
}

/// Experimental: Bán kính bo góc (dp).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct RadiusTokens {
    /// Không bo.
    pub none: f32,
    /// Nhỏ (ô nhập, nút).
    pub small: f32,
    /// Vừa (thẻ, panel).
    pub medium: f32,
    /// Lớn (hộp thoại).
    pub large: f32,
}

impl RadiusTokens {
    /// Experimental: Dựng từ bốn bán kính (dp): không bo, nhỏ, vừa, lớn.
    pub const fn new(none: f32, small: f32, medium: f32, large: f32) -> Self {
        Self {
            none,
            small,
            medium,
            large,
        }
    }
}

/// Experimental: Thang khoảng cách (dp).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct SpacingTokens {
    /// Rất nhỏ.
    pub xs: f32,
    /// Nhỏ.
    pub sm: f32,
    /// Vừa.
    pub md: f32,
    /// Lớn.
    pub lg: f32,
    /// Rất lớn.
    pub xl: f32,
}

impl SpacingTokens {
    /// Experimental: Dựng từ năm mức (dp): xs, sm, md, lg, xl.
    ///
    /// Bên ngoài crate, struct literal không còn dựng được (`#[non_exhaustive]`), phải dùng hàm này:
    ///
    /// ```
    /// use macon_ui::themes::SpacingTokens;
    /// let s = SpacingTokens::new(1.0, 2.0, 3.0, 4.0, 5.0);
    /// assert_eq!(s.md, 3.0);
    /// ```
    ///
    /// ```compile_fail,E0639
    /// use macon_ui::themes::SpacingTokens;
    /// let _ = SpacingTokens { xs: 1.0, sm: 2.0, md: 3.0, lg: 4.0, xl: 5.0 };
    /// ```
    pub const fn new(xs: f32, sm: f32, md: f32, lg: f32, xl: f32) -> Self {
        Self { xs, sm, md, lg, xl }
    }
}

/// Experimental: Chữ: họ font, thang cỡ (dp) và độ cao một "dòng" khi cuộn.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Typography {
    /// Họ font mặc định. Token chưa có độ đậm: đặt trên phần tử bằng `Element::font_weight`.
    pub family: FontFamily,
    /// Chú thích.
    pub caption: f32,
    /// Nội dung.
    pub body: f32,
    /// Tiêu đề phần.
    pub title: f32,
    /// Tiêu đề lớn.
    pub headline: f32,
    /// Số dp một "dòng" khi đổi `ScrollDelta::Lines` sang dp.
    pub scroll_line_height: f32,
    /// Họ font đơn cách (mặc định `Monospace`): terminal, mã, số thẳng cột.
    pub mono: FontFamily,
    /// Cỡ chữ đơn cách (dp).
    pub mono_size: f32,
}

impl Typography {
    fn style(&self, size: f32) -> TextStyle {
        TextStyle::new(size).with_family(self.family)
    }

    /// Experimental: Kiểu chữ chú thích.
    pub fn caption_style(&self) -> TextStyle {
        self.style(self.caption)
    }

    /// Experimental: Kiểu chữ nội dung.
    pub fn body_style(&self) -> TextStyle {
        self.style(self.body)
    }

    /// Experimental: Kiểu chữ tiêu đề phần.
    pub fn title_style(&self) -> TextStyle {
        self.style(self.title)
    }

    /// Experimental: Kiểu chữ tiêu đề lớn.
    pub fn headline_style(&self) -> TextStyle {
        self.style(self.headline)
    }

    /// Experimental: Kiểu chữ đơn cách (`mono` ở cỡ `mono_size`).
    pub fn mono_style(&self) -> TextStyle {
        TextStyle::new(self.mono_size).with_family(self.mono)
    }

    /// Experimental: Kiểu chữ theo vai trò (`TextRole`): `Caption`, `Body`, `Title`, `Headline` dùng thang
    /// cỡ của theme với họ `family`; `Mono` dùng [`Typography::mono_style`].
    pub fn style_for(&self, role: TextRole) -> TextStyle {
        match role {
            TextRole::Caption => self.caption_style(),
            TextRole::Body => self.body_style(),
            TextRole::Title => self.title_style(),
            TextRole::Headline => self.headline_style(),
            TextRole::Mono => self.mono_style(),
        }
    }
}

/// Experimental: Kích thước điều khiển và vùng bấm (dp). Cỡ tối thiểu theo WCAG 2.5.8 (AA).
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct ControlTokens {
    /// Vùng bấm tối thiểu mỗi chiều (WCAG 2.5.8): 24.
    pub min_target: f32,
    /// Chiều cao nút và ô nhập: 32.
    pub control_height: f32,
    /// Chiều cao điều khiển gọn (hàng danh sách, nút trong thanh công cụ): 28.
    pub compact_height: f32,
    /// Chiều cao thanh tab: 36.
    pub tab_bar_height: f32,
    /// Chiều cao thanh trạng thái: 24.
    pub status_bar_height: f32,
    /// Chiều rộng thanh bên: 240.
    pub sidebar_width: f32,
    /// Chiều cao một hàng danh sách: 28.
    pub list_row_height: f32,
    /// Cạnh nút đóng tab: 28 (khuyến nghị của spec; tối thiểu 24 = `min_target`).
    pub tab_close_size: f32,
    /// Cạnh biểu tượng: 16.
    pub icon_size: f32,
    /// Bề dày vòng focus: 2.
    pub focus_ring_width: f32,
    /// Bề dày viền `outline`: 1.
    pub outline_width: f32,
    /// Bề dày thanh cuộn: 6. Thanh cuộn không phải vùng bấm riêng: kéo/cuộn bằng bánh xe và bàn phím, nên
    /// không chịu ràng buộc `min_target`.
    pub scrollbar_width: f32,
    /// Experimental: Bề dày vạch kéo của `split_pane`: 8 (xem [`crate::widgets::split`] về cỡ này so với `min_target`).
    pub splitter_size: f32,
}

impl ControlTokens {
    /// Experimental: Dựng từ mười hai kích thước (dp), theo thứ tự trường: `min_target`, `control_height`,
    /// `compact_height`, `tab_bar_height`, `status_bar_height`, `sidebar_width`, `list_row_height`,
    /// `tab_close_size`, `icon_size`, `focus_ring_width`, `outline_width`, `scrollbar_width`. `splitter_size` là 8; gán
    /// trường đó để đổi.
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        min_target: f32,
        control_height: f32,
        compact_height: f32,
        tab_bar_height: f32,
        status_bar_height: f32,
        sidebar_width: f32,
        list_row_height: f32,
        tab_close_size: f32,
        icon_size: f32,
        focus_ring_width: f32,
        outline_width: f32,
        scrollbar_width: f32,
    ) -> Self {
        Self {
            min_target,
            control_height,
            compact_height,
            tab_bar_height,
            status_bar_height,
            sidebar_width,
            list_row_height,
            tab_close_size,
            icon_size,
            focus_ring_width,
            outline_width,
            scrollbar_width,
            splitter_size: 8.0,
        }
    }

    /// Experimental: Mọi chiều cao/cạnh của điều khiển bấm được kèm tên (mỗi giá trị phải ≥ `min_target`).
    pub fn target_sizes(&self) -> [(&'static str, f32); 6] {
        [
            ("control_height", self.control_height),
            ("compact_height", self.compact_height),
            ("tab_bar_height", self.tab_bar_height),
            ("status_bar_height", self.status_bar_height),
            ("list_row_height", self.list_row_height),
            ("tab_close_size", self.tab_close_size),
        ]
    }
}

/// Experimental: Thời lượng chuyển động.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct MotionTokens {
    /// Nhanh (hover, nhấn).
    pub fast: Duration,
    /// Vừa.
    pub normal: Duration,
    /// Chậm (xuất hiện/biến mất).
    pub slow: Duration,
    /// Chu kỳ nhấp nháy con trỏ nhập liệu.
    pub caret_blink: Duration,
}

impl MotionTokens {
    /// Experimental: Dựng từ bốn thời lượng: nhanh, vừa, chậm, chu kỳ nhấp nháy con trỏ.
    pub const fn new(
        fast: Duration,
        normal: Duration,
        slow: Duration,
        caret_blink: Duration,
    ) -> Self {
        Self {
            fast,
            normal,
            slow,
            caret_blink,
        }
    }
}

/// Experimental: Bộ token giao diện. Các struct token là `#[non_exhaustive]`: bên ngoài crate hãy bắt đầu từ
/// `Theme::light()`/`dark()` rồi gán từng trường, không dựng bằng struct literal. Kích thước dp và chuyển động giống nhau ở hai chế độ; chỉ màu khác.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Theme {
    /// Sáng hay tối.
    pub mode: ThemeMode,
    /// Màu.
    pub colors: ColorTokens,
    /// Bo góc.
    pub radius: RadiusTokens,
    /// Khoảng cách.
    pub spacing: SpacingTokens,
    /// Chữ.
    pub typography: Typography,
    /// Chuyển động.
    pub motion: MotionTokens,
    /// Kích thước điều khiển và vùng bấm.
    pub controls: ControlTokens,
}

impl Theme {
    /// Experimental: Theme sáng.
    pub fn light() -> Self {
        Self::with_colors(
            ThemeMode::Light,
            ColorTokens {
                background: hex(0xFAFAFA),
                surface: hex(0xFFFFFF),
                on_background: hex(0x1C1C1C),
                on_surface: hex(0x1C1C1C),
                text_secondary: hex(0x595959),
                primary: hex(0x1A56DB),
                on_primary: hex(0xFFFFFF),
                error: hex(0xB3261E),
                on_error: hex(0xFFFFFF),
                border: hex(0xC8C8C8),
                focus_ring: hex(0x1A56DB),
                state_layers: StateLayers {
                    hover: 0.08,
                    pressed: 0.12,
                    disabled: 0.38,
                },
                surface_variant: hex(0xF0F0F0),
                // Chỉnh từ #2E7D32 của kế hoạch: chỉ đạt 4,499:1 trên `surface_variant`.
                success: hex(0x2C7A30),
                warning: hex(0x8A5A00),
                outline: hex(0x767676),
                selection: hex(0xBBD6FB),
                scrim: Color::new(0.0, 0.0, 0.0, 0.32),
            },
        )
    }

    /// Experimental: Theme tối.
    pub fn dark() -> Self {
        Self::with_colors(
            ThemeMode::Dark,
            ColorTokens {
                background: hex(0x121212),
                surface: hex(0x1E1E1E),
                on_background: hex(0xE8E8E8),
                on_surface: hex(0xE8E8E8),
                text_secondary: hex(0xA8A8A8),
                primary: hex(0x8AB4F8),
                on_primary: hex(0x0B1F3F),
                error: hex(0xF2B8B5),
                on_error: hex(0x601410),
                border: hex(0x444444),
                focus_ring: hex(0x8AB4F8),
                // Engine trộn alpha trong không gian tuyến tính, nên lớp sáng (`on_surface` α) trên nền tối sáng
                // hơn nhiều so với trộn trên kênh sRGB: hover 0,08 và pressed 0,12 làm `text_secondary` chỉ còn
                // 3,49:1 và 2,8:1 trên `surface`. 0,03 / 0,04 giữ ≥ 4,5:1 (xem `text_on_state_layers_keeps_aa`).
                state_layers: StateLayers {
                    hover: 0.03,
                    pressed: 0.04,
                    disabled: 0.38,
                },
                surface_variant: hex(0x2A2A2A),
                success: hex(0x5FD47A),
                warning: hex(0xE5C07B),
                outline: hex(0x7A7A7A),
                selection: hex(0x264F78),
                scrim: Color::new(0.0, 0.0, 0.0, 0.48),
            },
        )
    }

    fn with_colors(mode: ThemeMode, colors: ColorTokens) -> Self {
        Self {
            mode,
            colors,
            radius: RadiusTokens {
                none: 0.0,
                small: 4.0,
                medium: 8.0,
                large: 16.0,
            },
            spacing: SpacingTokens {
                xs: 4.0,
                sm: 8.0,
                md: 12.0,
                lg: 16.0,
                xl: 24.0,
            },
            typography: Typography {
                family: FontFamily::SansSerif,
                caption: 12.0,
                body: 14.0,
                title: 18.0,
                headline: 24.0,
                scroll_line_height: 20.0,
                mono: FontFamily::Monospace,
                mono_size: 14.0,
            },
            motion: MotionTokens {
                fast: Duration::from_millis(100),
                normal: Duration::from_millis(200),
                slow: Duration::from_millis(300),
                caret_blink: Duration::from_millis(530),
            },
            controls: ControlTokens {
                min_target: 24.0,
                control_height: 32.0,
                compact_height: 28.0,
                tab_bar_height: 36.0,
                status_bar_height: 24.0,
                sidebar_width: 240.0,
                list_row_height: 28.0,
                tab_close_size: 28.0,
                icon_size: 16.0,
                focus_ring_width: 2.0,
                outline_width: 1.0,
                scrollbar_width: 6.0,
                splitter_size: 8.0,
            },
        }
    }
}

impl Default for Theme {
    /// Theme sáng.
    fn default() -> Self {
        Self::light()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::styles::{blend_over, relative_luminance};
    use std::time::Duration;

    const NON_TEXT_MIN: f32 = WCAG_AA_NON_TEXT;

    fn both() -> [(&'static str, Theme); 2] {
        [("light", Theme::light()), ("dark", Theme::dark())]
    }

    #[test]
    fn modes_are_reported() {
        assert_eq!(Theme::light().mode, ThemeMode::Light);
        assert_eq!(Theme::dark().mode, ThemeMode::Dark);
        assert_eq!(Theme::default(), Theme::light());
    }

    #[test]
    fn light_and_dark_differ_and_dark_background_is_darker() {
        let (l, d) = (Theme::light(), Theme::dark());
        assert_ne!(l, d);
        assert!(relative_luminance(d.colors.background) < relative_luminance(l.colors.background));
        assert!(
            relative_luminance(d.colors.on_background) > relative_luminance(d.colors.background)
        );
        assert!(
            relative_luminance(l.colors.on_background) < relative_luminance(l.colors.background)
        );
    }

    #[test]
    fn text_pairs_meet_wcag_aa_in_both_themes() {
        for (name, theme) in both() {
            for (pair, fg, bg) in theme.colors.text_pairs() {
                let r = contrast_ratio(fg, bg);
                assert!(
                    r >= WCAG_AA_NORMAL_TEXT,
                    "{name}/{pair}: tương phản {r:.2} < {WCAG_AA_NORMAL_TEXT}"
                );
            }
        }
    }

    #[test]
    fn text_pairs_cover_every_text_role() {
        let names: Vec<_> = Theme::light()
            .colors
            .text_pairs()
            .iter()
            .map(|p| p.0)
            .collect();
        for expected in [
            "on_background/background",
            "on_surface/surface",
            "text_secondary/surface",
            "text_secondary/background",
            "on_primary/primary",
            "primary/surface",
            "on_error/error",
        ] {
            assert!(names.contains(&expected), "thiếu cặp {expected}");
        }
    }

    #[test]
    fn focus_ring_is_visible_on_background_and_surface() {
        for (name, t) in both() {
            for bg in [t.colors.background, t.colors.surface] {
                let r = contrast_ratio(t.colors.focus_ring, bg);
                assert!(
                    r >= NON_TEXT_MIN,
                    "{name}: focus ring {r:.2} < {NON_TEXT_MIN}"
                );
            }
        }
    }

    #[test]
    fn all_colors_are_opaque_and_in_range() {
        for (name, t) in both() {
            for (token, c) in t.colors.all() {
                assert!(
                    [c.r, c.g, c.b].iter().all(|v| (0.0..=1.0).contains(v)),
                    "{name}/{token}: kênh ngoài [0,1]"
                );
                assert_eq!(c.a, 1.0, "{name}/{token}: phải đục");
            }
        }
    }

    #[test]
    fn state_layer_alphas_are_valid_and_ordered() {
        for (name, t) in both() {
            let s = t.colors.state_layers;
            for (what, v) in [
                ("hover", s.hover),
                ("pressed", s.pressed),
                ("disabled", s.disabled),
            ] {
                assert!(v > 0.0 && v < 1.0, "{name}/{what}: {v}");
            }
            assert!(s.hover < s.pressed, "{name}: nhấn phải đậm hơn hover");
        }
    }

    #[test]
    fn dimension_tokens_are_finite_non_negative_and_increasing() {
        for (name, t) in both() {
            let r = t.radius;
            let radii = [r.none, r.small, r.medium, r.large];
            let s = t.spacing;
            let spaces = [s.xs, s.sm, s.md, s.lg, s.xl];
            let y = &t.typography;
            let sizes = [y.caption, y.body, y.title, y.headline];
            for (what, scale) in [
                ("radius", &radii[..]),
                ("spacing", &spaces[..]),
                ("type", &sizes[..]),
            ] {
                assert!(
                    scale.iter().all(|v| v.is_finite() && *v >= 0.0),
                    "{name}/{what}"
                );
                assert!(
                    scale.windows(2).all(|w| w[0] < w[1]),
                    "{name}/{what} phải tăng dần"
                );
            }
            assert_eq!(r.none, 0.0);
            assert!(
                y.scroll_line_height > y.body,
                "{name}: dòng cuộn phải cao hơn chữ body"
            );
        }
    }

    #[test]
    fn dimension_tokens_are_the_same_in_both_themes() {
        let (l, d) = (Theme::light(), Theme::dark());
        assert_eq!(l.radius, d.radius);
        assert_eq!(l.spacing, d.spacing);
        assert_eq!(l.typography, d.typography);
        assert_eq!(l.motion, d.motion);
        assert_eq!(l.controls, d.controls);
    }

    #[test]
    fn motion_durations_are_ordered_and_bounded() {
        let m = Theme::light().motion;
        assert!(Duration::ZERO < m.fast && m.fast < m.normal && m.normal < m.slow);
        assert!(m.slow <= Duration::from_millis(500));
        assert!(m.caret_blink >= Duration::from_millis(400));
    }

    #[test]
    fn text_style_helpers_use_theme_sizes() {
        let t = Theme::light();
        assert_eq!(t.typography.body_style().size, t.typography.body);
        assert_eq!(t.typography.caption_style().size, t.typography.caption);
        assert_eq!(t.typography.title_style().size, t.typography.title);
        assert_eq!(t.typography.headline_style().size, t.typography.headline);
        assert_eq!(t.typography.body_style().max_width, None);
    }

    #[test]
    fn contrast_checks_pass_in_both_themes() {
        for (name, t) in both() {
            let checks = t.colors.contrast_checks();
            assert!(checks.len() >= 44, "{name}: chỉ {} cặp", checks.len());
            for c in &checks {
                let r = c.ratio();
                assert!(
                    c.passes(),
                    "{name}/{}: tương phản {r:.3} < {}",
                    c.name,
                    c.min
                );
                assert!(
                    c.min == WCAG_AA_NORMAL_TEXT || c.min == WCAG_AA_NON_TEXT,
                    "{name}/{}: ngưỡng lạ {}",
                    c.name,
                    c.min
                );
            }
        }
    }

    #[test]
    fn contrast_checks_cover_the_required_pairs_with_the_right_thresholds() {
        let t = Theme::light().colors;
        let checks = t.contrast_checks();
        let min_of = |name: &str| {
            checks
                .iter()
                .find(|c| c.name == name)
                .unwrap_or_else(|| panic!("thiếu cặp {name}"))
                .min
        };
        for fg in [
            "on_surface",
            "text_secondary",
            "primary",
            "success",
            "warning",
            "error",
        ] {
            for bg in ["background", "surface", "surface_variant"] {
                assert_eq!(min_of(&format!("{fg}/{bg}")), WCAG_AA_NORMAL_TEXT);
            }
        }
        for name in [
            "on_primary/primary",
            "on_error/error",
            "on_surface/selection",
        ] {
            assert_eq!(min_of(name), WCAG_AA_NORMAL_TEXT);
        }
        for fg in [
            "outline",
            "focus_ring",
            "icon:primary",
            "icon:success",
            "icon:warning",
            "icon:error",
        ] {
            for bg in ["background", "surface", "surface_variant"] {
                assert_eq!(min_of(&format!("{fg}/{bg}")), WCAG_AA_NON_TEXT);
            }
        }
        assert_eq!(min_of("focus_ring/selection"), WCAG_AA_NON_TEXT);
        // Tên không trùng nhau.
        let mut names: Vec<_> = checks.iter().map(|c| c.name).collect();
        names.sort_unstable();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "tên cặp bị trùng");
        // Đối chiếu giá trị thật với từng token.
        let c = checks.iter().find(|c| c.name == "outline/surface").unwrap();
        assert_eq!((c.fg, c.bg), (t.outline, t.surface));
    }

    #[test]
    fn a_failing_pair_is_detected_by_the_check_type() {
        let c = ContrastCheck::new("x", hex(0x777777), Color::WHITE, WCAG_AA_NORMAL_TEXT);
        assert!(!c.passes());
        let ok = ContrastCheck::new("x", hex(0x777777), Color::WHITE, WCAG_AA_NON_TEXT);
        assert!(ok.passes());
    }

    #[test]
    fn border_is_decorative_and_outline_is_the_meaningful_edge() {
        for (name, t) in both() {
            let c = t.colors;
            for bg in [c.background, c.surface] {
                assert!(
                    contrast_ratio(c.border, bg) < WCAG_AA_NON_TEXT,
                    "{name}: border đã đạt 3:1, đổi nghĩa mất tác dụng"
                );
                assert!(contrast_ratio(c.outline, bg) >= WCAG_AA_NON_TEXT, "{name}");
            }
            assert!(
                !c.contrast_checks()
                    .iter()
                    .any(|k| k.name.starts_with("border"))
            );
        }
    }

    #[test]
    fn text_on_state_layers_keeps_aa() {
        for (name, t) in both() {
            let c = t.colors;
            let s = c.state_layers;
            for (state, alpha) in [("hover", s.hover), ("pressed", s.pressed)] {
                let layer = Color::new(c.on_surface.r, c.on_surface.g, c.on_surface.b, alpha);
                for (bg_name, bg) in [
                    ("surface", c.surface),
                    ("surface_variant", c.surface_variant),
                ] {
                    let blended = blend_over(layer, bg);
                    let r = contrast_ratio(c.on_surface, blended);
                    assert!(
                        r >= WCAG_AA_NORMAL_TEXT,
                        "{name}: on_surface trên {state}/{bg_name}: {r:.2}"
                    );
                }
                // Chữ phụ trên lớp trạng thái phủ `surface` (nền thường gặp của hàng hover).
                let r = contrast_ratio(c.text_secondary, blend_over(layer, c.surface));
                assert!(
                    r >= WCAG_AA_NORMAL_TEXT,
                    "{name}: text_secondary trên {state}/surface: {r:.2}"
                );
            }
            let r = contrast_ratio(c.on_surface, c.surface_variant);
            assert!(
                r >= WCAG_AA_NORMAL_TEXT,
                "{name}: on_surface/surface_variant {r:.2}"
            );
        }
    }

    #[test]
    fn dimension_tokens_follow_grid() {
        for (name, t) in both() {
            let s = t.spacing;
            for (what, v) in [
                ("xs", s.xs),
                ("sm", s.sm),
                ("md", s.md),
                ("lg", s.lg),
                ("xl", s.xl),
            ] {
                assert_eq!(
                    v % 4.0,
                    0.0,
                    "{name}: spacing.{what} = {v} không chia hết cho 4"
                );
            }
            let c = t.controls;
            assert!(c.min_target >= 24.0, "{name}: WCAG 2.5.8");
            for (what, v) in c.target_sizes() {
                assert!(v >= c.min_target, "{name}: {what} = {v} < min_target");
            }
            assert!(t.typography.caption >= 12.0, "{name}: caption");
            assert!(c.control_height > c.compact_height, "{name}");
            for (what, v) in [
                ("sidebar_width", c.sidebar_width),
                ("icon_size", c.icon_size),
                ("focus_ring_width", c.focus_ring_width),
                ("outline_width", c.outline_width),
                ("scrollbar_width", c.scrollbar_width),
            ] {
                assert!(v.is_finite() && v > 0.0, "{name}: {what} = {v}");
            }
            assert!(c.focus_ring_width > c.outline_width, "{name}");
            // Giá trị theo kế hoạch (mục 3.2).
            assert_eq!(
                (
                    c.control_height,
                    c.tab_bar_height,
                    c.status_bar_height,
                    c.sidebar_width
                ),
                (32.0, 36.0, 24.0, 240.0)
            );
        }
    }

    #[test]
    fn mono_typography_defaults_to_monospace_at_body_size() {
        let y = Theme::light().typography;
        assert_eq!(y.mono, FontFamily::Monospace);
        assert_eq!(y.mono_size, 14.0);
        let st = y.mono_style();
        assert_eq!(st.size, 14.0);
        assert_eq!(st.family, FontFamily::Monospace);
        assert_eq!(y.body_style().family, FontFamily::SansSerif);
    }

    #[test]
    fn named_extends_all_and_scrim_is_the_only_translucent_token() {
        for (name, t) in both() {
            let all = t.colors.all();
            let named = t.colors.named();
            assert_eq!(named.len(), all.len() + 6);
            assert_eq!(&named[..all.len()], &all[..], "{name}: thứ tự all() bị đổi");
            for (token, c) in &named {
                assert!(
                    [c.r, c.g, c.b].iter().all(|v| (0.0..=1.0).contains(v)),
                    "{name}/{token}"
                );
                if *token == "scrim" {
                    assert!(c.a > 0.0 && c.a < 1.0, "{name}: scrim phải có alpha");
                    assert_eq!((c.r, c.g, c.b), (0.0, 0.0, 0.0), "{name}: scrim đen");
                } else {
                    assert_eq!(c.a, 1.0, "{name}/{token}: phải đục");
                }
            }
            let mut names: Vec<_> = named.iter().map(|n| n.0).collect();
            names.sort_unstable();
            let n = names.len();
            names.dedup();
            assert_eq!(names.len(), n);
        }
        let (l, d) = (Theme::light().colors.scrim.a, Theme::dark().colors.scrim.a);
        assert!(l < d, "scrim tối phải đậm hơn scrim sáng");
    }

    #[test]
    fn role_returns_the_matching_token() {
        let c = Theme::dark().colors;
        let named: std::collections::HashMap<_, _> = c.named().into_iter().collect();
        for (role, token) in [
            (ColorRole::Background, "background"),
            (ColorRole::Surface, "surface"),
            (ColorRole::SurfaceVariant, "surface_variant"),
            (ColorRole::OnBackground, "on_background"),
            (ColorRole::OnSurface, "on_surface"),
            (ColorRole::TextSecondary, "text_secondary"),
            (ColorRole::Primary, "primary"),
            (ColorRole::OnPrimary, "on_primary"),
            (ColorRole::Error, "error"),
            (ColorRole::OnError, "on_error"),
            (ColorRole::Success, "success"),
            (ColorRole::Warning, "warning"),
            (ColorRole::Outline, "outline"),
            (ColorRole::Border, "border"),
            (ColorRole::FocusRing, "focus_ring"),
            (ColorRole::Selection, "selection"),
            (ColorRole::Scrim, "scrim"),
        ] {
            assert_eq!(c.role(role), named[token], "{token}");
        }
        // Hai vai trò trỏ vào hai trường riêng: đổi một trường không kéo theo trường kia.
        let mut custom = c;
        custom.on_background = Color::rgb(0.25, 0.5, 0.75);
        assert_eq!(custom.role(ColorRole::OnBackground), custom.on_background);
        assert_eq!(custom.role(ColorRole::OnSurface), c.on_surface);
        assert_ne!(
            custom.role(ColorRole::OnBackground),
            custom.role(ColorRole::OnSurface)
        );
    }

    #[test]
    fn built_in_themes_set_on_background_equal_to_on_surface() {
        for (name, t) in both() {
            assert_eq!(t.colors.on_surface, t.colors.on_background, "{name}");
        }
    }

    #[test]
    fn selection_is_distinct_from_the_surfaces_it_sits_on() {
        for (name, t) in both() {
            let c = t.colors;
            for bg in [c.background, c.surface, c.surface_variant] {
                assert_ne!(c.selection, bg, "{name}");
            }
            assert_ne!(c.surface_variant, c.surface, "{name}");
            assert_ne!(c.surface_variant, c.background, "{name}");
        }
    }
}
