//! [`audit_targets`]: kiểm vùng bấm tối thiểu (WCAG 2.5.8) của các widget nhận click hoặc focus.

use crate::engine::geometry::Size;
use crate::id::WidgetId;
use crate::layouts::LayoutTree;

/// Sai số khi so kích thước (layout snap vào pixel vật lý nên 24 dp có thể lệch cỡ 1e-5).
const EPSILON: f32 = 1e-3;

/// Experimental: Một widget có vùng bấm nhỏ hơn mức tối thiểu.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TargetIssue {
    /// Widget vi phạm.
    pub id: WidgetId,
    /// Kích thước hộp (dp) của nó trong layout; `0 x 0` nếu id không có trong layout.
    pub size: Size,
    /// Mức tối thiểu đã yêu cầu cho mỗi chiều (dp).
    pub min: f32,
}

/// Experimental: Mọi widget trong `interactive` phải có hộp layout ít nhất `min` x `min` dp (WCAG 2.5.8 là
/// 24 dp, token `min_target`). Trả các widget vi phạm theo thứ tự đầu vào; id không có trong `layout` bị báo
/// với kích thước `0 x 0`. Lấy danh sách `interactive` bằng `Harness::interactive_ids`.
pub fn audit_targets(layout: &LayoutTree, interactive: &[WidgetId], min: f32) -> Vec<TargetIssue> {
    interactive
        .iter()
        .filter_map(|id| {
            let size = layout.get(id).map_or(Size::new(0.0, 0.0), |n| n.rect.size);
            // Kích thước không hữu hạn (NaN làm mọi phép so sánh `false`) cũng là vi phạm.
            let big_enough = size.width.is_finite()
                && size.height.is_finite()
                && size.width + EPSILON >= min
                && size.height + EPSILON >= min;
            let too_small = !big_enough;
            too_small.then(|| TargetIssue {
                id: id.clone(),
                size,
                min,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::geometry::{Point, Rect};
    use crate::layouts::LayoutNode;

    fn layout_of(sizes: &[(&str, f32, f32)]) -> (LayoutTree, Vec<WidgetId>) {
        let ids: Vec<_> = sizes
            .iter()
            .map(|(k, ..)| WidgetId::from_keys([*k]))
            .collect();
        let nodes = sizes
            .iter()
            .zip(&ids)
            .map(|(&(_, w, h), id)| {
                LayoutNode::new(
                    id.clone(),
                    "button",
                    Rect::new(Point::new(0.0, 0.0), Size::new(w, h)),
                )
            })
            .collect();
        (LayoutTree::from_nodes(nodes), ids)
    }

    #[test]
    fn a_non_finite_size_is_a_violation_not_a_pass() {
        let (layout, ids) = layout_of(&[
            ("ok", 24.0, 24.0),
            ("nan_w", f32::NAN, 40.0),
            ("nan_h", 40.0, f32::NAN),
            ("inf", f32::INFINITY, 40.0),
        ]);
        let bad: Vec<_> = audit_targets(&layout, &ids, 24.0)
            .into_iter()
            .map(|issue| issue.id)
            .collect();
        assert_eq!(bad, ids[1..], "chỉ 24 x 24 đạt; NaN và vô cực bị báo");
    }
}
