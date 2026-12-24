//! Chú thích của một phần tử ([`Element::tooltip`](crate::components::Element::tooltip)): chữ ngắn hiện cạnh nó, trên mọi thứ khác.
//!
//! # Khi nào hiện
//! - Con trỏ ở trên phần tử 500 ms (rê bên trong nó không tính lại), hoặc phần tử nhận focus bằng Tab, Shift+Tab hay hợp phím
//!   thoát focus và 500 ms trôi qua. Focus do nhấp chuột hay do app đặt (`UiCx::focus`) không tính.
//! - Phần tử lồng nhau: phần tử **trong cùng** có chú thích. Phần tử vô hiệu vẫn có. Với bàn phím chỉ xét chính widget đang focus,
//!   không xét tổ tiên.
//! - Chỉ một chú thích một lúc: của thiết bị dùng sau cùng.
//!
//! # Khi nào ẩn
//! Con trỏ rời phần tử, focus đi nơi khác, nhấn nút chuột bất kỳ, cuộn, nhấn phím bất kỳ, cửa sổ mất focus, hoặc một `Modal` hay
//! `Popup` mở phía trên. Sau khi ẩn vì nhấn, cuộn hay phím, chú thích chỉ hiện lại khi con trỏ hay focus rời phần tử rồi quay lại. Esc
//! ẩn chú thích **và** vẫn làm việc của nó (đóng modal, tới app).
//!
//! # Không đụng gì khác
//! Chú thích không nhận focus, không chặn nhấp hay cuộn, không có trong cây và không có id. Hiện và ẩn chỉ vẽ lại một khung, không
//! gọi `view`; đứng yên thì không có khung hay hẹn giờ nào. App không nhận thông điệp nào về nó, nên thông tin chỉ có ở chú thích
//! là thông tin người dùng màn hình cảm ứng không thấy: đừng để điều cần thiết ở đó.
//!
//! # Vẽ
//! Chữ `caption`, xuống dòng ở 320 dp (hay bề rộng cửa sổ, nếu hẹp hơn), nền `surface`, viền. Nằm dưới phần tử và trùng mép trái;
//! không đủ chỗ thì lật lên trên, rồi kẹp vào cửa sổ (cùng quy tắc với [`Popup`](crate::widgets::popup::Popup)). Chú thích cao hơn cửa
//! sổ bị cắt ở đáy.
//!
//! # Giới hạn
//! Chỉ chữ, một kiểu; khoảng chờ cố định. Hàng của `ListView`, `VirtualList` và `Table` không có chú thích riêng (widget trong ô thì
//! có).

use std::sync::Arc;

use crate::engine::display_list::{RectPrimitive, TextPrimitive};
use crate::engine::geometry::{Point, Rect, Size};
use crate::host::UiHost;
use crate::id::WidgetId;
use crate::layouts::popup_origin;
use crate::painter::{Painter, has_area};
use crate::themes::Theme;

/// Bề rộng tối đa của chữ, dp.
const MAX_TEXT_WIDTH: f32 = 320.0;

/// Chú thích đã đặt chỗ của một khung.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TooltipFrame {
    /// Phần tử mang chú thích.
    pub(crate) owner: WidgetId,
    rect: Rect,
    /// Góc trên trái của chữ.
    text_at: Point,
    text: Arc<str>,
    wrap_width: f32,
}

impl TooltipFrame {
    /// Đo chữ bằng `host` rồi đặt khung cạnh `anchor` (phần thấy được của `owner`) trong cửa sổ `window`. `None` khi không có chỗ
    /// cho chữ nào.
    pub(crate) fn place(
        (owner, anchor, text): (&WidgetId, Rect, &Arc<str>),
        window: Rect,
        theme: &Theme,
        scale: f32,
        host: &mut dyn UiHost,
    ) -> Option<Self> {
        let (across, down) = (theme.spacing.sm, theme.spacing.xs);
        let wrap_width = (window.size.width - 2.0 * across).min(MAX_TEXT_WIDTH);
        if wrap_width <= 0.0 {
            return None;
        }
        let style = theme.typography.caption_style().with_max_width(wrap_width);
        let measured = host.measure_text(text, &style);
        // Làm tròn lên pixel để viền phải và dưới nằm trên lưới.
        let up = |v: f32| (v * scale).ceil() / scale;
        let size = Size::new(
            up(measured.width + 2.0 * across).min(window.size.width),
            up(measured.height + 2.0 * down).min(window.size.height),
        );
        let origin = popup_origin(window, size, Some(anchor), down, scale);
        let rect = Rect::new(origin, size);
        has_area(rect).then(|| Self {
            owner: owner.clone(),
            rect,
            text_at: Point::new(origin.x + across, origin.y + down),
            text: Arc::clone(text),
            wrap_width,
        })
    }
}

/// Vẽ chú thích: khung rồi chữ, không cắt theo tổ tiên nào của phần tử.
pub(crate) fn paint(painter: &mut Painter<'_>, frame: &TooltipFrame) {
    let theme = painter.theme;
    painter.set_clip(None);
    painter.rect(
        RectPrimitive::new(frame.rect, theme.colors.surface)
            .rounded(theme.radius.small)
            .bordered(theme.controls.outline_width, theme.colors.outline),
    );
    let style = theme
        .typography
        .caption_style()
        .with_max_width(frame.wrap_width);
    let at = Point::new(painter.snap(frame.text_at.x), painter.snap(frame.text_at.y));
    painter.text(TextPrimitive::new(
        at,
        &*frame.text,
        theme.colors.on_surface,
        style,
    ));
}
