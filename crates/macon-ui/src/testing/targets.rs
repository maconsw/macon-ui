//! [`audit_targets`]: kiểm vùng bấm tối thiểu (WCAG 2.5.8) của các widget nhận click hoặc focus.

use crate::app::UiApp;
use crate::components::kinds::split::SplitAxis;
use crate::engine::geometry::{Point, Rect, Size};
use crate::id::WidgetId;
use crate::runtime::Ui;

/// Sai số khi so kích thước (layout snap vào pixel vật lý nên 24 dp có thể lệch cỡ 1e-5).
const EPSILON: f32 = 1e-3;

/// Bề dày tối thiểu của vạch `split_pane`, dp (ngoại lệ ghi ở [`audit_targets`]).
const SPLITTER_THICKNESS: f32 = 8.0;

/// Experimental: Một widget có vùng bấm nhỏ hơn mức tối thiểu.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TargetIssue {
    /// Widget vi phạm.
    pub id: WidgetId,
    /// Vùng bấm thật (dp): **đúng vùng mà hit-test dùng** cho widget này ở khung đã dựng gần nhất (xem
    /// [`audit_targets`]). Rect `0 x 0` tại gốc toạ độ nếu id không có trong khung đó.
    pub region: Rect,
    /// Kích thước của `region` (dp): có một chiều bằng 0 nếu widget bị cắt hoàn toàn.
    pub size: Size,
    /// Mức tối thiểu đã yêu cầu cho mỗi chiều (dp).
    pub min: f32,
}

/// Experimental: Mọi widget trong `interactive` phải có vùng bấm ít nhất `min` x `min` dp (WCAG 2.5.8 là
/// 24 dp, token `min_target`), đo trên khung đã dựng gần nhất của `app`.
///
/// Vùng bấm **là chính vùng mà hit-test dùng**, lấy từ chỉ mục input của `app` (cùng một hàm với hit-test, thứ tự focus
/// và `Harness::click`), không tính lại từ layout: hộp layout giao vùng cắt của các tổ tiên (ví dụ `ScrollView`), giao
/// cửa sổ, và rỗng nếu widget là hậu duệ của một modal không có vùng với tới được (modal rộng hoặc cao 0, ngoài cửa sổ hay
/// bị clip hết: nội dung tràn ra ngoài modal vẫn được vẽ nhưng không bấm được). Hộp 40 x 40 chỉ lộ ra 4 x 40 thì đo
/// 4 x 40. Hệ quả: kết quả phụ thuộc vị trí cuộn lúc kiểm, nên kiểm ở đúng vị trí cuộn muốn bảo đảm. Không xét phạm vi
/// modal hay widget khác che lên (như [`TargetIssue::region`]); lọc theo phạm vi là việc của `interactive_ids`.
///
/// **Ngoại lệ của dự án cho vạch của `split_pane`** ([`crate::widgets::split`]): dọc bề dày của vạch chỉ đòi 8 dp (hằng số, không
/// theo token `splitter_size`; `min` nhỏ hơn 8 thì đòi `min`), dọc chiều dài vẫn đòi `min`. Vạch mặc định vì vậy qua phép kiểm
/// này nhưng **không** đạt 2.5.8; muốn đạt thì app nâng `Theme::controls.splitter_size` lên 24. Thay cho kéo có phím, nhưng thao
/// tác chuột không cần kéo (2.5.7) là việc của app.
///
/// Trả các widget vi phạm theo thứ tự đầu vào; id không có trong khung bị báo với kích thước `0 x 0`, widget có vùng
/// rỗng với một chiều bằng 0 (`Harness::interactive_ids` đã bỏ widget có vùng rỗng vì chúng không bấm được). Lấy danh
/// sách `interactive` bằng `Harness::interactive_ids`, `app` bằng `Harness::ui_app`.
pub fn audit_targets<A: Ui>(app: &UiApp<A>, interactive: &[WidgetId], min: f32) -> Vec<TargetIssue>
where
    A::Msg: Clone + 'static,
{
    audit(
        |id| app.effective_hit_rect(id),
        |id| app.splitter_axis(id),
        interactive,
        min,
    )
}

/// Phần thuần của [`audit_targets`]: `region` trả vùng hit-test của một id (`None`: không có trong khung), `splitter` trả trục nếu
/// id là vạch của `split_pane`.
fn audit(
    region: impl Fn(&WidgetId) -> Option<Rect>,
    splitter: impl Fn(&WidgetId) -> Option<SplitAxis>,
    interactive: &[WidgetId],
    min: f32,
) -> Vec<TargetIssue> {
    interactive
        .iter()
        .filter_map(|id| {
            let region =
                region(id).unwrap_or_else(|| Rect::new(Point::new(0.0, 0.0), Size::new(0.0, 0.0)));
            let size = region.size;
            let thin = min.min(SPLITTER_THICKNESS);
            let (width, height) = match splitter(id) {
                Some(SplitAxis::Row) => (thin, min),
                Some(SplitAxis::Column) => (min, thin),
                None => (min, min),
            };
            // Kích thước không hữu hạn (NaN làm mọi phép so sánh `false`) cũng là vi phạm.
            let big_enough = size.width.is_finite()
                && size.height.is_finite()
                && size.width + EPSILON >= width
                && size.height + EPSILON >= height;
            let too_small = !big_enough;
            too_small.then(|| TargetIssue {
                id: id.clone(),
                region,
                size,
                min,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_non_finite_size_is_a_violation_not_a_pass() {
        let rects = [
            ("ok", 24.0, 24.0),
            ("nan_w", f32::NAN, 40.0),
            ("nan_h", 40.0, f32::NAN),
            ("inf", f32::INFINITY, 40.0),
        ];
        let ids: Vec<_> = rects
            .iter()
            .map(|(k, ..)| WidgetId::from_keys([*k]))
            .collect();
        let region = |id: &WidgetId| {
            ids.iter()
                .zip(&rects)
                .find(|(i, _)| *i == id)
                .map(|(_, &(_, w, h))| Rect::new(Point::new(0.0, 0.0), Size::new(w, h)))
        };
        let bad: Vec<_> = audit(region, |_| None, &ids, 24.0)
            .into_iter()
            .map(|issue| issue.id)
            .collect();
        assert_eq!(bad, ids[1..], "chỉ 24 x 24 đạt; NaN và vô cực bị báo");
    }

    #[test]
    fn an_unknown_id_is_reported_as_zero_by_zero_at_the_origin() {
        let ghost = WidgetId::from_keys(["ghost"]);
        let issues = audit(|_| None, |_| None, std::slice::from_ref(&ghost), 24.0);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].id, ghost);
        assert_eq!(
            issues[0].region,
            Rect::new(Point::new(0.0, 0.0), Size::new(0.0, 0.0))
        );
        assert_eq!(issues[0].size, Size::new(0.0, 0.0));
    }
}
