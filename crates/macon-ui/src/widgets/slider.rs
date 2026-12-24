//! `Slider` (experimental, U-FORMS): thanh trượt chọn một số trong một khoảng.
//!
//! App giữ giá trị và đưa giá trị mới ở mỗi lần `view`; núm luôn vẽ theo giá trị đó, kể cả khi đang kéo.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::slider::Slider;
//!
//! #[derive(Clone)]
//! enum Msg {
//!     Volume(f64),
//! }
//!
//! let volume = 40.0;
//! let view: Element<Msg> =
//!     Element::slider(Slider::new(volume, Msg::Volume).range(0.0, 100.0).step(5.0));
//! ```
//!
//! # `on_change` phát trong lúc kéo
//!
//! Mỗi lần con trỏ sang một giá trị mới thì phát ngay một lần, không đợi nhả; lần nhả chỉ phát nếu chính vị trí nhả đổi giá trị. Lý do:
//! app giữ giá trị nên núm chỉ dời khi app nhận được số mới, và app hiện được con số cạnh thanh trượt trong lúc kéo. Phát lúc nhả thì
//! widget phải giữ một giá trị tạm mà app không thấy. Việc nặng (ghi đĩa, gọi mạng) thì app tự hoãn; đặt [`Slider::step`] để
//! giảm số lần phát.
//!
//! Trong một lần kéo, và giữa hai lần `view`, giá trị vừa phát không được phát lại. Thao tác tới trước lần `view` kế tính từ giá trị vừa
//! phát: hai lần nhấn → đi hai bước, End rồi Home về lại `min`. App bỏ qua giá trị thì núm ở lại chỗ cũ, và sau lần `view` đó thao tác
//! mới lại tính từ giá trị của app, nên cùng một giá trị có thể được phát lần nữa.
//!
//! # Chuột và phím
//!
//! | Thao tác | Kết quả |
//! |---|---|
//! | nhấn trên núm | không đổi giá trị; kéo giữ nguyên khoảng lệch giữa con trỏ và núm |
//! | nhấn trên rãnh | núm nhảy tới con trỏ, phát ngay, rồi kéo tiếp được |
//! | kéo ra ngoài widget | vẫn kéo (capture), kẹp ở hai đầu |
//! | cửa sổ mất focus, widget bị vô hiệu hay bị modal che | thôi kéo, giữ giá trị đã phát sau cùng |
//! | widget bị cuộn khuất hẳn khi đang kéo | như trên, kể cả khi nó hiện lại trước lúc nhả; khuất một phần thì vẫn kéo |
//! | con lăn | không đổi giá trị; cuộn vùng cuộn chứa nó |
//! | →, ↑ / ←, ↓ | một bước; không có bước thì 1 % khoảng |
//! | PageUp / PageDown | 10 % khoảng, làm tròn theo bước, ít nhất một bước |
//! | Home / End | `min` / `max` |
//!
//! Giữ phím thì đi tiếp. Phím bị nuốt trong lúc kéo.
//!
//! # Vẽ
//!
//! Rãnh nằm ngang, phần đã tô từ mép trái tới núm, rồi núm tròn 16 dp. Rộng 160 dp (chưa kể đệm) và cao `controls.control_height` khi app
//! không đặt cỡ.
//!
//! | Phần | Nền thường | Nền `Primary` | Nền `Selection` |
//! |---|---|---|---|
//! | rãnh | `outline` | `on_primary` | `on_surface` |
//! | phần đã tô, núm | `primary` | `on_primary` | `primary` |
//!
//! Hover và nhấn phủ lớp trạng thái lên núm; vô hiệu thì mọi màu mờ đi. `surface`, `border`, `radius`, `color` và `tone` không có tác dụng.

use super::checkbox::{colors, state_layer};
use crate::components::{Element, ElementKind};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::{Point, Rect, Size};
use crate::painter::{NodeCtx, Painter, has_area};

pub use crate::components::kinds::slider::Slider;

/// Đường kính của núm (dp).
const THUMB: f32 = 16.0;

/// Bề dày của rãnh (dp).
const TRACK: f32 = 4.0;

impl<Msg> Element<Msg> {
    /// Experimental: Thanh trượt chọn một số trong một khoảng (xem [`crate::widgets::slider`]).
    #[must_use]
    pub fn slider(s: Slider<Msg>) -> Self {
        Self::new(ElementKind::Slider(s))
    }
}

/// Đường đi của tâm núm trong vùng nội dung: hoành độ đầu (tính từ mép trái của vùng) và độ dài. Dùng chung cho vẽ và input.
pub(crate) fn travel(width: f32) -> (f32, f32) {
    (THUMB / 2.0, (width - THUMB).max(0.0))
}

/// `x` (từ mép trái của vùng nội dung) có trên núm đang có tâm ở `centre` không.
pub(crate) fn on_thumb(x: f32, centre: f32) -> bool {
    (x - centre).abs() <= THUMB / 2.0
}

/// Vẽ rãnh, phần đã tô, núm và lớp trạng thái của núm.
pub(crate) fn paint<Msg>(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, slider: &Slider<Msg>) {
    let content = ctx.node.content;
    if !has_area(content) {
        return;
    }
    let scale = painter.scale;
    let px = |dp: f32| (dp * scale).round();
    // Tính bằng pixel vật lý. Rãnh cùng chẵn lẻ với núm thì hai tâm trùng nhau mà mọi cạnh vẫn trên lưới.
    let thumb = px(THUMB);
    let mut track = px(TRACK).max(1.0);
    if (thumb - track) % 2.0 != 0.0 {
        track += 1.0;
    }
    let (left, width) = (px(content.origin.x), px(content.size.width));
    let middle = (content.origin.y + content.size.height / 2.0) * scale;
    let top = (middle - thumb / 2.0).round();
    let (start, length) = travel(content.size.width);
    let centre = (start + length * slider.fraction(slider.value())) * scale;
    let at = (centre - thumb / 2.0).round();
    let rect = |x: f32, y: f32, w: f32, h: f32| {
        Rect::new(
            Point::new(x / scale, y / scale),
            Size::new(w / scale, h / scale),
        )
    };

    let disabled = ctx.style.disabled;
    let (base, _) = colors(painter, ctx.backdrop, false);
    let (accent, _) = colors(painter, ctx.backdrop, true);
    let rest = painter.fade(base.border.unwrap_or(base.fill), disabled);
    let accent = painter.fade(accent.fill, disabled);
    let line = top + (thumb - track) / 2.0;
    let radius = track / scale / 2.0;
    painter.rect(RectPrimitive::new(rect(left, line, width, track), rest).rounded(radius));
    let done = rect(left, line, (at + thumb / 2.0).min(width), track);
    painter.rect(RectPrimitive::new(done, accent).rounded(radius));
    let knob = rect(left + at, top, thumb, thumb);
    let radius = thumb / scale / 2.0;
    painter.rect(RectPrimitive::new(knob, accent).rounded(radius));
    if let Some(layer) = state_layer(painter, ctx) {
        painter.rect(RectPrimitive::new(knob, layer).rounded(radius));
    }
}
