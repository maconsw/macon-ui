//! `ScrollView` dọc (U7): vẽ thanh cuộn, và hai bước chốt khung của cuộn (ghi độ lệch đã kẹp về runtime, thực hiện
//! yêu cầu "cuộn vào tầm nhìn").
//!
//! # Mô hình
//!
//! - **Trạng thái:** `WidgetState::scroll_offset` (dp, độ lệch của nội dung so với đỉnh vùng nhìn) nằm trong
//!   [`UiRuntime`]; chỉ setter `set_scroll_offset` đổi nó. `layout` đọc nó, kẹp vào `[0, max_offset]`, snap vào
//!   pixel vật lý và dời mọi hậu duệ lên đúng chừng đó ([`LayoutNode::scroll`](crate::layouts::LayoutNode::scroll)).
//!   Hình học trong `LayoutTree` (`rect`, `content`, `clip`) vì vậy đã là hình học **trên màn**: hit-test, vẽ và
//!   cắt dùng thẳng nó, không có phép đổi toạ độ nào khác.
//! - **Nguồn đổi:** con lăn (`dispatch::scroll`), phím khi `ScrollView` có focus, kéo thanh cuộn (capture), và
//!   `UiCx::scroll_into_view` / focus bằng phím (yêu cầu thực hiện ở `apply_request`). Mỗi lần đổi chỉ xin một khung
//!   **layout lại** (không dựng lại `view`: `UiRuntime::needs_relayout`).
//! - **Thanh cuộn** (ADR 0017 H4: lớp vẽ ngoài thứ tự cây): con trượt rộng `controls.scrollbar_width` (6 dp) sát mép
//!   phải, vẽ **sau** mọi hậu duệ của `ScrollView` (đè lên nội dung) và trước vòng focus; chỉ có khi nội dung dài hơn
//!   vùng nhìn và con trượt còn ít nhất một pixel vật lý hành trình trong dải. Màu `outline` (đạt tương phản thành phần
//!   giao diện 3:1), `text_secondary` khi đang nhấn (kéo).
//!   Đầu vào vẽ của nó: `LayoutNode::scroll`, `rect`, `clip`, `WidgetState::pressed`, `StyleProps::disabled`.

use crate::engine::display_list::RectPrimitive;
use crate::layouts::{LayoutNode, LayoutTree};
use crate::paint::Painter;
use crate::runtime::UiRuntime;

/// Vẽ con trượt của `node` (không vẽ gì khi `node` không cuộn được). Gọi sau khi đã vẽ mọi hậu duệ của `node`, với
/// vùng clip của `node` đã đặt.
pub(crate) fn paint_scrollbar(
    painter: &mut Painter<'_>,
    node: &LayoutNode,
    pressed: bool,
    disabled: bool,
) {
    let Some(thumb) = node.scroll.and_then(|scroll| scroll.thumb) else {
        return;
    };
    let colors = &painter.theme.colors;
    let base = if pressed {
        colors.text_secondary
    } else {
        colors.outline
    };
    let color = painter.fade(base, disabled);
    painter.rect(RectPrimitive::new(thumb, color).rounded(thumb.size.width / 2.0));
}

/// Ghi độ lệch đã kẹp của layout về runtime: `scroll_offset` lỗi thời (nội dung co lại, đổi cỡ) hoặc không hợp lệ
/// (NaN) được đưa về khoảng `[0, max_offset]`. Chỉ ghi khi **phải kẹp**, không ghi giá trị đã snap: chuyển động
/// nhỏ hơn một pixel vật lý (touchpad) phải được cộng dồn chứ không bị làm tròn mất.
pub(crate) fn sync_offsets(runtime: &mut UiRuntime, layout: &LayoutTree) {
    for node in layout.nodes() {
        let Some(scroll) = node.scroll else {
            continue;
        };
        let Some(stored) = runtime.scroll_offset(&node.id) else {
            continue;
        };
        let clamped = if stored.is_nan() {
            0.0
        } else {
            stored.clamp(0.0, scroll.max_offset)
        };
        if stored != clamped {
            runtime.set_scroll_offset(&node.id, clamped);
        }
    }
}

/// Thực hiện yêu cầu "cuộn vào tầm nhìn" đang chờ (nếu có) trên `layout` của khung vừa tính: với mỗi `ScrollView` tổ
/// tiên của đích, từ trong ra ngoài, cuộn **ít nhất có thể** để hộp của đích nằm trong `rect` của nó (đích cao hơn
/// vùng nhìn thì căn đỉnh), kẹp vào `[0, max_offset]`; rồi dời hộp theo phần đã cuộn để tính tiếp cho tổ tiên ngoài
/// hơn. Trả `true` nếu có độ lệch nào đổi (layout phải tính lại). Đích không có trong `layout` thì yêu cầu bị bỏ; yêu
/// cầu do focus sinh ra mà đích đã mất focus cũng bị bỏ (`UiRuntime::take_scroll_request`).
pub(crate) fn apply_request(runtime: &mut UiRuntime, layout: &LayoutTree) -> bool {
    let Some(target) = runtime.take_scroll_request() else {
        return false;
    };
    let Some(node) = layout.get(&target) else {
        return false;
    };
    let nodes = layout.nodes();
    let mut rect = node.rect;
    let mut moved = false;
    let mut current = node.parent;
    while let Some(index) = current {
        let ancestor = &nodes[index];
        if let Some(scroll) = ancestor.scroll {
            let view = ancestor.rect;
            let top_gap = rect.origin.y - view.origin.y;
            let bottom_gap =
                (rect.origin.y + rect.size.height) - (view.origin.y + view.size.height);
            let need = if top_gap < 0.0 || rect.size.height > view.size.height {
                top_gap
            } else if bottom_gap > 0.0 {
                bottom_gap
            } else {
                0.0
            };
            let target_offset = (scroll.offset + need).clamp(0.0, scroll.max_offset);
            let applied = target_offset - scroll.offset;
            if applied != 0.0 {
                runtime.set_scroll_offset(&ancestor.id, target_offset);
                rect.origin.y -= applied;
                moved = true;
            }
        }
        current = ancestor.parent;
    }
    moved
}
