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

/// Experimental: A widget whose hit area is smaller than the minimum.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TargetIssue {
    /// The offending widget.
    pub id: WidgetId,
    /// The real hit area (dp): **exactly the area hit-test uses** for this widget in the most recently built frame (see
    /// [`audit_targets`]). A `0 x 0` rect at the origin if the id is not in that frame.
    pub region: Rect,
    /// The size of `region` (dp): one dimension is 0 if the widget is completely clipped.
    pub size: Size,
    /// The minimum requested for each dimension (dp).
    pub min: f32,
}

/// Experimental: Every widget in `interactive` must have a hit area of at least `min` x `min` dp (WCAG 2.5.8 is
/// 24 dp, token `min_target`), measured on the `app`'s most recently built frame.
///
/// The hit area **is the very area hit-test uses**, taken from the `app`'s input index (the same function as hit-test,
/// focus order and `Harness::click`), not recomputed from layout: the layout box intersected with the ancestors' clip
/// regions (for example `ScrollView`), intersected with the window, and empty if the widget is a descendant of a modal
/// that has no reachable area (modal of width or height 0, outside the window or clipped away: content overflowing
/// the modal is still painted but cannot be clicked). A 40 x 40 box of which only 4 x 40 shows measures 4 x 40.
/// Consequence: the result depends on the scroll position at check time, so check at the exact scroll position you
/// want to guarantee. Modal scope or other widgets covering it are not considered (as in [`TargetIssue::region`]);
/// filtering by scope is the job of `interactive_ids`.
///
/// **Project exception for the `split_pane` divider** ([`crate::widgets::split`]): across the divider's thickness only
/// 8 dp is required (a constant, not following the `splitter_size` token; a `min` below 8 requires `min`), along its
/// length `min` is still required. The default divider therefore passes this check but does **not** meet 2.5.8; to
/// meet it the app raises `Theme::controls.splitter_size` to 24. Keyboard is the alternative to dragging, but a mouse
/// operation that needs no dragging (2.5.7) is the app's job.
///
/// **Text in a line is exempt** (WCAG 2.5.8 "inline"): a [`RichText`](crate::widgets::rich_text::RichText) is as tall as
/// its lines, and is only reported when no part of it can be reached.
///
/// Returns the offending widgets in input order; an id not in the frame is reported with size `0 x 0`, a widget with
/// an empty area with one dimension 0 (`Harness::interactive_ids` already drops widgets with an empty area since they
/// cannot be clicked). Get the `interactive` list with `Harness::interactive_ids`, and `app` with `Harness::ui_app`.
pub fn audit_targets<A: Ui>(app: &UiApp<A>, interactive: &[WidgetId], min: f32) -> Vec<TargetIssue>
where
    A::Msg: Clone + 'static,
{
    audit(
        |id| app.effective_hit_rect(id),
        |id| app.splitter_axis(id),
        |id| app.layout().get(id).is_some_and(|node| node.rich.is_some()),
        interactive,
        min,
    )
}

/// Phần thuần của [`audit_targets`]: `region` trả vùng hit-test của một id (`None`: không có trong khung), `splitter` trả trục nếu
/// id là vạch của `split_pane`, `inline`: id là chữ của `RichText`.
fn audit(
    region: impl Fn(&WidgetId) -> Option<Rect>,
    splitter: impl Fn(&WidgetId) -> Option<SplitAxis>,
    inline: impl Fn(&WidgetId) -> bool,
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
            let area = size.width > 0.0 && size.height > 0.0;
            let (width, height) = match splitter(id) {
                _ if area && inline(id) => (0.0, 0.0),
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
        let bad: Vec<_> = audit(region, |_| None, |_| false, &ids, 24.0)
            .into_iter()
            .map(|issue| issue.id)
            .collect();
        assert_eq!(bad, ids[1..], "chỉ 24 x 24 đạt; NaN và vô cực bị báo");
    }

    #[test]
    fn an_unknown_id_is_reported_as_zero_by_zero_at_the_origin() {
        let ghost = WidgetId::from_keys(["ghost"]);
        let issues = audit(
            |_| None,
            |_| None,
            |_| true,
            std::slice::from_ref(&ghost),
            24.0,
        );
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].id, ghost);
        assert_eq!(
            issues[0].region,
            Rect::new(Point::new(0.0, 0.0), Size::new(0.0, 0.0))
        );
        assert_eq!(issues[0].size, Size::new(0.0, 0.0));
    }
}
