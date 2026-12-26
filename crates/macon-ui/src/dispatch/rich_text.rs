//! Chọn và chép chữ của `RichText` (U-RICH-TEXT). Vùng chọn ở `WidgetState::rich_text`; ở đây chỉ có lần kéo đang giữ
//! ([`RichDrag`]).
//!
//! | Sự kiện | Vùng chọn |
//! |---|---|
//! | nhấn lần 1, 2, 3 trở lên ([`press`]) | rỗng tại con trỏ; từ; đoạn văn |
//! | nhấn kèm Shift | từ điểm neo đang có tới con trỏ |
//! | rê ([`drag_to`]), nhả ([`release`]) | từ đơn vị đã nhấn tới con trỏ, theo cùng đơn vị |
//! | Ctrl+A, Ctrl+C, Ctrl+Insert ([`key`]) | cả chữ; không đổi, chép |
//! | mất focus cửa sổ, nhấn mới, mất capture, lần chạm bị huỷ | giữ nguyên; lần kéo bị bỏ |
//! | khung mới ([`sync`]) | theo `TextSelection::on_text` |

use std::ops::Range;

use super::{Behavior, Env, InputIndex, InputNode};
use crate::engine::geometry::Point;
use crate::engine::input::{Key, Modifiers};
use crate::engine::text_index::{Direction, word_boundary};
use crate::id::WidgetId;
use crate::layouts::rich::{Hit, RichLayout};
use crate::runtime::UiRuntime;
use crate::text_edit::{ClipboardKey, EditCommand, clipboard_key, command_for_key};

/// Đơn vị mà lần kéo chọn theo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unit {
    Letter,
    Word,
    Paragraph,
}

/// Lần kéo chọn chữ đang giữ.
#[derive(Debug, Clone)]
pub(super) struct RichDrag {
    id: WidgetId,
    unit: Unit,
    /// Thứ đã nhấn (một điểm khi chọn theo chữ cái): luôn nằm trong vùng chọn.
    origin: Range<usize>,
}

/// Từ, dấu câu hay khoảng trắng chứa chữ cái ở `at`, không ra ngoài đoạn văn. Ranh giới từ nằm giữa một grapheme (chữ Thái,
/// Lào có U+0E33, U+0EB3) thì dời ra ngoài grapheme đó.
fn word_at(layout: &RichLayout, at: usize) -> Range<usize> {
    let para = layout.para_at(at);
    let text = &layout.text()[para.clone()];
    let at = at - para.start;
    let bounds = layout.letters(para.start);
    // Đầu của chữ cái kế tiếp. Ranh giới từ cuối cùng trước nó là đầu từ, hoặc nằm giữa chữ cái ở `at`.
    let next = bounds[bounds.partition_point(|&b| b <= at).min(bounds.len() - 1)];
    // `at` và `next` là ranh giới grapheme của đoạn văn, nên hai lời gọi không lỗi.
    let end = word_boundary(text, at, Direction::Forward).unwrap_or(text.len());
    let start = word_boundary(text, next, Direction::Backward).unwrap_or(0);
    let end = bounds[bounds.partition_point(|&b| b < end)];
    let start = bounds[bounds.partition_point(|&b| b <= start) - 1];
    para.start + start..para.start + end
}

/// (điểm neo, con trỏ) khi kéo từ `origin` tới `hit`.
fn extend(layout: &RichLayout, unit: Unit, origin: &Range<usize>, hit: Hit) -> (usize, usize) {
    let over = match unit {
        Unit::Letter => hit.caret..hit.caret,
        Unit::Word => word_at(layout, hit.cell),
        Unit::Paragraph => layout.para_at(hit.cell),
    };
    if over.start < origin.start {
        (origin.end, over.start)
    } else {
        (origin.start, over.end.max(origin.end))
    }
}

/// Chữ của `node` và chỗ của `position` trên đó.
fn hit<Msg>(node: &InputNode<Msg>, position: Point) -> Option<(&RichLayout, Hit)> {
    let layout = node.rich.as_deref()?;
    let origin = node.content.origin;
    let at = Point::new(position.x - origin.x, position.y - origin.y);
    Some((layout, layout.hit(at)))
}

fn select<Msg>(env: &mut Env<'_, Msg>, id: &WidgetId, (anchor, caret): (usize, usize)) {
    if env.runtime.select_text(id, anchor, caret) {
        env.host.request_redraw();
    }
}

/// Nhấn nút chính tại `position` trên `node` (đã giữ capture), lần thứ `clicks` của chuỗi nhấp.
pub(super) fn press<Msg>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    position: Point,
    clicks: Option<u32>,
) {
    if !matches!(node.behavior, Behavior::RichText) {
        return;
    }
    let Some((layout, hit)) = hit(node, position) else {
        return;
    };
    let held = env.runtime.state(&node.id);
    let anchor = held.and_then(|state| Some(state.rich_text.as_ref()?.anchor));
    let (unit, origin) = match (anchor, clicks) {
        (Some(anchor), _) if env.input.modifiers.shift => (Unit::Letter, anchor..anchor),
        (_, None | Some(0 | 1)) => (Unit::Letter, hit.caret..hit.caret),
        (_, Some(2)) => (Unit::Word, word_at(layout, hit.cell)),
        (_, Some(_)) => (Unit::Paragraph, layout.para_at(hit.cell)),
    };
    select(env, &node.id, extend(layout, unit, &origin, hit));
    env.input.rich_drag = Some(RichDrag {
        id: node.id.clone(),
        unit,
        origin,
    });
}

/// Con trỏ tới `position` khi đang kéo. Capture không còn thuộc phần tử, hoặc vùng chọn đã bị bỏ (chữ khác) nên không còn
/// chứa thứ đã nhấn, thì bỏ lần kéo.
pub(super) fn drag_to<Msg>(env: &mut Env<'_, Msg>, position: Point) {
    let Some(drag) = env.input.rich_drag.take() else {
        return;
    };
    let index = env.index;
    if env.runtime.capture().owner() != Some(&drag.id) {
        return;
    }
    let Some((layout, hit)) = index.node(&drag.id).and_then(|node| hit(node, position)) else {
        return;
    };
    // Vùng chọn luôn gồm `origin`, và nó còn thì chữ tới hết nó không đổi: `origin` vẫn đúng trên chữ mới.
    let state = env.runtime.state(&drag.id);
    let held = state.and_then(|state| Some(state.rich_text.as_ref()?.range()));
    if !held.is_some_and(|held| held.start <= drag.origin.start && drag.origin.end <= held.end) {
        return;
    }
    let range = extend(layout, drag.unit, &drag.origin, hit);
    select(env, &drag.id, range);
    env.input.rich_drag = Some(drag);
}

/// Nhả nút chính tại `position`: một lần rê cuối, rồi thôi kéo.
pub(super) fn release<Msg>(env: &mut Env<'_, Msg>, position: Point) {
    drag_to(env, position);
    env.input.rich_drag = None;
}

/// Phím trên `node` đang focus; `false`: không phải phím của nó.
pub(super) fn key<Msg>(
    env: &mut Env<'_, Msg>,
    node: &InputNode<Msg>,
    key: &Key,
    modifiers: Modifiers,
) -> bool {
    if clipboard_key(key, modifiers) == Some(ClipboardKey::Copy) {
        let state = env.runtime.state(&node.id);
        let selection = state.and_then(|state| state.rich_text.as_ref());
        if let Some(text) = selection.and_then(|selection| selection.selected()) {
            // Clipboard bận hay chữ quá dài: không có gì để làm thêm, vùng chọn còn nguyên để bấm lại.
            let _ = env.host.set_clipboard_text(text.to_owned());
        }
        return true;
    }
    if command_for_key(key, modifiers) == Some(EditCommand::SelectAll) {
        env.runtime.select_all_text(&node.id);
        env.host.request_redraw();
        return true;
    }
    false
}

/// Đưa chữ của khung vừa dựng vào vùng chọn của mọi `RichText`.
pub(crate) fn sync<Msg>(index: &InputIndex<Msg>, runtime: &mut UiRuntime) {
    for node in &index.nodes {
        if let Some(layout) = &node.rich {
            let on = matches!(node.behavior, Behavior::RichText) && !node.disabled;
            runtime.sync_rich_text(&node.id, on.then(|| layout.text()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::kinds::rich_text::RichText;
    use crate::engine::text::{FontFamily, TextStyle};
    use crate::layouts::FixedAdvanceMeasure;
    use crate::layouts::rich::{PlainText, RichShape};

    fn layout(text: &str) -> std::sync::Arc<RichLayout> {
        let mut measure = FixedAdvanceMeasure::default();
        let shape = RichShape::measure(
            &RichText::new([text]),
            &TextStyle::new(10.0),
            FontFamily::Monospace,
            &mut PlainText(&mut measure),
            None,
        );
        RichLayout::new(shape, None, None)
    }

    #[test]
    fn a_word_never_crosses_a_paragraph() {
        let layout = layout("một hai, ba\nbốn");
        let word = |at| &layout.text()[word_at(&layout, at)];
        assert_eq!(word(0), "một");
        assert_eq!(word("một".len()), " ");
        assert_eq!(word("một hai".len()), ",");
        assert_eq!(word("một hai, b".len()), "ba");
        assert_eq!(word("một hai, ba\n".len()), "bốn");
        assert_eq!(
            word_at(&layout, layout.text().len()).end,
            layout.text().len()
        );
    }

    /// Ranh giới từ của UAX #29 có thể nằm giữa một grapheme (U+0E33, U+0EB3): vùng chọn vẫn gồm trọn grapheme và chứa chữ
    /// cái đã nhấn.
    #[test]
    fn a_word_never_splits_a_letter() {
        for (text, at, expected) in [
            ("กำ", 0, 0..6),
            ("x กำ", 2, 2..8),
            ("x ขกำ y", 5, 5..11),
            ("abcำ", 0, 0..6),
            ("ຂໍ ກຳ", "ຂໍ ".len(), "ຂໍ ".len().."ຂໍ ກຳ".len()),
        ] {
            assert_eq!(word_at(&layout(text), at), expected, "{text:?}");
        }
    }
}
