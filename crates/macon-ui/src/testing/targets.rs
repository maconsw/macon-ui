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
    /// Kích thước vùng bấm thật (dp): hộp layout giao với vùng cắt của tổ tiên và với cửa sổ (rect của nút gốc), cùng
    /// hàm `reachable_rect` mà hit-test dùng; `0 x 0` nếu id không có trong layout, và có một chiều bằng 0 nếu bị cắt
    /// hoàn toàn.
    pub size: Size,
    /// Mức tối thiểu đã yêu cầu cho mỗi chiều (dp).
    pub min: f32,
}

/// Experimental: Mọi widget trong `interactive` phải có vùng bấm ít nhất `min` x `min` dp (WCAG 2.5.8 là
/// 24 dp, token `min_target`). Vùng bấm là hộp layout **giao với vùng cắt** của các tổ tiên (ví dụ
/// `ScrollView`) **và với cửa sổ** (rect của nút gốc, tức nút đầu tiên của `layout`): hộp 40 x 40 chỉ lộ ra 4 x 40
/// thì đo 4 x 40, dù bị `ScrollView` hay mép cửa sổ cắt; đúng vùng mà hit-test coi là của widget (cùng hàm
/// `reachable_rect`). Hệ quả: kết quả phụ thuộc vị trí cuộn lúc kiểm, nên kiểm ở đúng vị trí cuộn muốn bảo đảm.
/// Trả các widget vi phạm theo thứ tự đầu vào; id không có trong `layout` bị báo với kích thước `0 x 0`, widget bị cắt hoàn toàn với một chiều bằng 0
/// (`Harness::interactive_ids` đã bỏ widget có vùng rỗng, tức rect kích thước 0 hoặc bị cắt hoàn toàn, vì chúng không bấm được). Lấy danh sách `interactive` bằng `Harness::interactive_ids`.
pub fn audit_targets(layout: &LayoutTree, interactive: &[WidgetId], min: f32) -> Vec<TargetIssue> {
    interactive
        .iter()
        .filter_map(|id| {
            let size = layout
                .reachable_rect(id)
                .map_or(Size::new(0.0, 0.0), |rect| rect.size);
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

    /// Hộp 40 x 40 với vùng cắt cho trước (`None`: không cắt).
    fn clipped(clip: Option<Rect>) -> (LayoutTree, Vec<WidgetId>) {
        let id = WidgetId::from_keys(["b"]);
        let mut node = LayoutNode::new(
            id.clone(),
            "button",
            Rect::new(Point::new(0.0, 0.0), Size::new(40.0, 40.0)),
        );
        node.clip = clip;
        (LayoutTree::from_nodes(vec![node]), vec![id])
    }

    #[test]
    fn the_target_is_measured_through_the_clip() {
        let region = |w, h| Some(Rect::new(Point::new(0.0, 0.0), Size::new(w, h)));
        let (layout, ids) = clipped(None);
        assert!(audit_targets(&layout, &ids, 24.0).is_empty(), "không cắt");
        let (layout, ids) = clipped(region(100.0, 100.0));
        assert!(
            audit_targets(&layout, &ids, 24.0).is_empty(),
            "cắt rộng hơn hộp"
        );
        let (layout, ids) = clipped(region(4.0, 100.0));
        let issues = audit_targets(&layout, &ids, 24.0);
        assert_eq!(issues.len(), 1, "cắt một phần: hộp 40 x 40 chỉ còn 4 x 40");
        assert_eq!(issues[0].size, Size::new(4.0, 40.0));
        let (layout, ids) = clipped(Some(Rect::new(
            Point::new(50.0, 50.0),
            Size::new(10.0, 10.0),
        )));
        let issues = audit_targets(&layout, &ids, 24.0);
        assert_eq!(issues.len(), 1, "cắt hoàn toàn");
        assert_eq!(issues[0].size, Size::new(0.0, 0.0));
    }

    /// Review overlay-r6 #1: nút 40 x 40 chỉ còn 4 x 40 trong cửa sổ (nút gốc 100 x 100) bị đo 4 x 40 như hit-test, kể
    /// cả khi không có `clip` nào; nằm hẳn ngoài cửa sổ thì có một chiều bằng 0.
    #[test]
    fn the_target_is_measured_through_the_window_edge() {
        let at = |x: f32, y: f32| {
            let root = LayoutNode::new(
                WidgetId::from_keys(["root"]),
                "stack",
                Rect::new(Point::new(0.0, 0.0), Size::new(100.0, 100.0)),
            );
            let id = WidgetId::from_keys(["b"]);
            let button = LayoutNode::new(
                id.clone(),
                "button",
                Rect::new(Point::new(x, y), Size::new(40.0, 40.0)),
            );
            (LayoutTree::from_nodes(vec![root, button]), vec![id])
        };
        let (layout, ids) = at(10.0, 10.0);
        assert!(
            audit_targets(&layout, &ids, 24.0).is_empty(),
            "trọn trong cửa sổ"
        );
        let (layout, ids) = at(96.0, 10.0);
        let issues = audit_targets(&layout, &ids, 24.0);
        assert_eq!(issues.len(), 1, "mép phải cắt: 40 x 40 chỉ còn 4 x 40");
        assert_eq!(issues[0].size, Size::new(4.0, 40.0));
        let (layout, ids) = at(10.0, 90.0);
        assert_eq!(
            audit_targets(&layout, &ids, 24.0)[0].size,
            Size::new(40.0, 10.0)
        );
        let (layout, ids) = at(150.0, 10.0);
        let size = audit_targets(&layout, &ids, 24.0)[0].size;
        assert_eq!(size.width, 0.0, "hẳn ngoài cửa sổ: một chiều bằng 0");
    }
}
