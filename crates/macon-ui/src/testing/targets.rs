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
            let too_small = size.width + EPSILON < min || size.height + EPSILON < min;
            too_small.then(|| TargetIssue {
                id: id.clone(),
                size,
                min,
            })
        })
        .collect()
}
