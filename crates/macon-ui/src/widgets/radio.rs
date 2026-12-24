//! `RadioGroup` (experimental, U-FORMS): nhóm chọn đúng một mục.
//!
//! App giữ chỉ số mục đang chọn: widget hiện [`RadioGroup::selected`] và phát `on_select(chỉ số)` khi người dùng chọn mục khác;
//! app đổi chỉ số trong `update`.
//!
//! ```
//! use macon_ui::components::Element;
//! use macon_ui::widgets::radio::RadioGroup;
//!
//! #[derive(Debug, Clone, PartialEq)]
//! enum Msg {
//!     Size(usize),
//! }
//!
//! let size = Some(1);
//! let view: Element<Msg> =
//!     Element::radio_group(RadioGroup::new(["Nhỏ", "Vừa", "Lớn"], size, Msg::Size)).with_key("size");
//! ```
//!
//! Các mục xếp dọc, mỗi mục một nhãn một dòng; `Element::gap` đặt khoảng cách. Vùng bấm của một mục là cả hàng của nó, rộng bằng
//! nhóm. Nhấp mục đang chọn không phát gì.
//!
//! # Bàn phím
//!
//! Theo mẫu radio group của WAI-ARIA. Cả nhóm là **một** điểm dừng của Tab; vòng focus bao **mục hiện tại**: mục đang chọn, chưa có thì
//! mục đầu. Phím không kèm Ctrl, Alt hay Logo:
//!
//! | Phím | Việc |
//! |---|---|
//! | ↓, → | chọn mục sau mục hiện tại; ở cuối thì về đầu; giữ phím thì đi tiếp |
//! | ↑, ← | chọn mục trước; ở đầu thì về cuối; giữ phím thì đi tiếp |
//! | Space | chọn mục hiện tại nếu nó chưa được chọn |
//!
//! Tab vào nhóm không chọn gì. Trong một vùng cuộn, mục vừa chọn bằng phím được cuộn vào tầm nhìn. Vòng focus vẽ theo `selected`
//! của lần `view` gần nhất, nên app từ chối một lựa chọn thì nó cũng ở lại mục cũ.
//!
//! Thao tác (phím hay nhấp) tới trước lần `view` kế tính từ mục vừa phát: hai lần nhấn ↓ đi hai mục, chọn B rồi A thì phát cả hai.
//!
//! # Vẽ
//!
//! Như [`checkbox`](crate::widgets::checkbox), cùng bảng màu: ô tròn `controls.icon_size` rồi nhãn; mục đang chọn được tô và có một
//! chấm ở giữa, nên khác mục khác về hình, không chỉ về màu. `Element::surface` và `Element::border` vẽ nền và viền của nhóm;
//! `color`, `text_role`, `radius` và `tone` đặt trên nhóm không có tác dụng lên các mục. `Element::disabled` vô hiệu mọi mục; chưa
//! vô hiệu được riêng một mục.

use super::checkbox::{bar, colors, paint_label, square, state_layer};
use crate::components::kinds::checkbox::box_slot;
use crate::components::kinds::radio::{Radio, RadioSpec};
use crate::components::{Element, ElementKind};
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::Size;
use crate::painter::{NodeCtx, Painter, has_area};

pub use crate::components::kinds::radio::RadioGroup;

impl<Msg> Element<Msg> {
    /// Experimental: Nhóm chọn đúng một mục (xem [`crate::widgets::radio`]).
    #[must_use]
    pub fn radio_group(group: RadioGroup<Msg>) -> Self {
        let RadioGroup {
            options,
            selected,
            on_select,
        } = group;
        let mut node = Self::new(ElementKind::RadioGroup(RadioSpec {
            count: options.len(),
            selected,
            on_select,
        }));
        for (i, label) in options.into_iter().enumerate() {
            node = node.with_child(Self::new(ElementKind::Radio(Radio {
                label,
                selected: selected == Some(i),
            })));
        }
        node
    }
}

/// Cỡ (dp) của chấm trong ô cạnh 16 dp.
const DOT: Size = Size {
    width: 6.0,
    height: 6.0,
};

/// Vẽ ô tròn, lớp trạng thái, chấm, rồi nhãn của một mục.
pub(crate) fn paint(painter: &mut Painter<'_>, ctx: &NodeCtx<'_>, radio: &Radio) {
    let content = ctx.node.content;
    if !has_area(content) {
        return;
    }
    let theme = painter.theme;
    let disabled = ctx.style.disabled;
    let circle = square(painter, content);
    let radius = circle.size.height / 2.0;
    let (base, mark) = colors(painter, ctx.backdrop, radio.selected);
    let mut rect = RectPrimitive::new(circle, painter.fade(base.fill, disabled)).rounded(radius);
    if let Some(border) = base.border {
        let width = theme.controls.outline_width;
        rect = rect.bordered(width, painter.fade(border, disabled));
    }
    painter.rect(rect);
    if let Some(layer) = state_layer(painter, ctx) {
        painter.rect(RectPrimitive::new(circle, layer).rounded(radius));
    }
    if radio.selected {
        let dot = bar(painter, circle, DOT);
        let color = painter.fade(mark, disabled);
        painter.rect(RectPrimitive::new(dot, color).rounded(dot.size.height / 2.0));
    }
    paint_label(painter, ctx, &radio.label, box_slot(theme));
}
