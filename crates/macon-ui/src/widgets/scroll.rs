//! `ScrollView` dọc (U7) và `ScrollRow` ngang (ui#96): vẽ thanh cuộn, và hai bước chốt khung của cuộn (ghi độ lệch đã kẹp về runtime, thực hiện
//! yêu cầu "cuộn vào tầm nhìn").
//!
//! # Mô hình
//!
//! Mỗi vùng cuộn có **một** trục ([`ScrollInfo::axis`]) và một độ lệch; cuộn hai trục là hai vùng lồng nhau. Phần dưới viết cho
//! `ScrollView`; `ScrollRow` theo đúng các quy tắc đó trên trục ngang.
//!
//! - **Trạng thái:** `WidgetState::scroll_offset` (dp, độ lệch của nội dung so với đỉnh vùng nhìn) nằm trong
//!   [`UiRuntime`]; chỉ setter `set_scroll_offset` đổi nó. `layout` đọc nó, kẹp vào `[0, max_offset]`, snap vào
//!   pixel vật lý và dời mọi hậu duệ lên đúng chừng đó ([`LayoutNode::scroll`](crate::layouts::LayoutNode::scroll)).
//!   Hình học trong `LayoutTree` (`rect`, `content`, `clip`) vì vậy đã là hình học **trên màn**: hit-test, vẽ và
//!   cắt dùng thẳng nó, không có phép đổi toạ độ nào khác.
//! - **Nguồn đổi:** con lăn (`dispatch::scroll`), phím khi `ScrollView` có focus, kéo thanh cuộn (capture), và
//!   `UiCx::scroll_into_view` / focus bằng phím (yêu cầu thực hiện ở `apply_request`). Mỗi lần đổi chỉ xin một khung
//!   **layout lại** (không dựng lại `view`: `UiRuntime::needs_relayout`). Mọi nguồn báo qua **một** bộ phân xử,
//!   `ScrollIntent::arbitrate` (bảng ở mục "Phân xử" dưới đây).
//!
//! # Phân xử (Codex u7-r1 #5, r2 #3, #4, r4 #1)
//!
//! Một lớp lỗi đã lặp lại bốn vòng: yêu cầu cuộn **đang chờ** khung kế tiếp (do focus tự sinh, hay `scroll_into_view`)
//! giao nhau với một thao tác chuột/phím đến trước khung đó. Cách chữa chung: mọi nguồn đổi độ lệch báo một
//! `ScrollIntent` **trước** khi đổi gì (với lần kéo: trước khi lấy điểm neo), và **một** hàm quyết định yêu cầu đang
//! chờ (`PendingScroll`, tối đa một cho cả cây; cả hai kiểu ở `crate::widget_state::scroll`) còn sống hay không. Quy tắc:
//!
//! 1. **Thao tác trực tiếp** (nhấn con trượt/dải, rê khi kéo, con lăn mà một `ScrollView` nhận, phím mà một `ScrollView`
//!    dùng) huỷ **mọi** yêu cầu đang chờ (cả do focus lẫn tường minh): người dùng vừa tự chọn chỗ xem, ý định sau cùng
//!    thắng. Con lăn hay phím không `ScrollView` nào nhận không phải thao tác cuộn.
//! 2. **Focus đổi bằng bàn phím/app** (Tab, Shift+Tab, hợp phím thoát, `UiCx::focus*`, kể cả `focus` cho widget chưa có)
//!    thay yêu cầu đang chờ bằng `Focus(đích)`; **`scroll_into_view`** thay nó bằng `Explicit(đích)`: giữa các yêu cầu
//!    tự động, lời gọi sau cùng thắng theo thứ tự gọi. Focus lại widget **đang** giữ focus (Tab, `UiCx::focus*`) chỉ báo
//!    `Focus(đích)` khi đích đã cuộn khuất ở khung hiện tại (ui#95).
//!
//!    **(2b) Gõ vào ô nhập đang focus** (chữ, preedit, phím vừa đổi state của ô; ui#100) thay `None` và `Focus(_)` bằng
//!    `Caret(ô)`, và nhường `Explicit(B)`. `Caret` không đọc khung hiện tại nên phím đến sau con lăn trong cùng khung vẫn
//!    cuộn về. Nó được thực hiện (`reveal_caret`) sau khi khung có layout và hình học con trỏ của chữ mới: con trỏ thấy
//!    trọn thì không cuộn; không thì cuộn cả ô vào, ô cao hơn vùng nhìn thì chỉ dòng con trỏ.
//! 3. **Focus đổi bằng chuột** và **`blur`** chỉ huỷ `Focus(_)` và `Caret(_)`; `Explicit` giữ nguyên (không phải thao tác cuộn).
//!
//!    **(3b) Focus do modal đặt** (U-OVERLAY: widget ban đầu khi modal mở, đích trả về khi modal đóng; báo lúc chốt
//!    khung, sau focus đang chờ, và chỉ khi widget đó còn giữ focus) thay `None`, `Focus(_)` và `Caret(_)` bằng `Focus(đích)`:
//!    `Focus(X)` đang chờ với X ≠ đích sẽ bị bỏ ở quy tắc 4 vì X không giữ focus, nên thay nó không mất gì;
//!    `Explicit(B)` giữ nguyên, vì `scroll_into_view` là lời gọi tường minh của app trong cùng lượt cập nhật còn focus
//!    của modal là mặc định.
//! 4. **Lúc chốt khung**: `Focus(X)` chỉ thực hiện khi X **đang giữ focus** (sau khi focus đang chờ đã được áp);
//!    `Explicit(B)` khi B có trong khung; rồi yêu cầu bị xoá (không chờ khung sau).
//! 5. **Lần kéo đang diễn ra** không đổi các quy tắc trên; nó chỉ **neo lại** (điểm neo = toạ độ lần rê trước, độ lệch =
//!    độ lệch runtime) ở lần rê kế tiếp khi độ lệch runtime khác giá trị lần kéo đã ghi (một nguồn khác đã đổi nó: con
//!    lăn, phím, yêu cầu đã thực hiện, kẹp khi nội dung co) hay hình học của con trượt đổi. Nhờ vậy nội dung không bao giờ
//!    nhảy ở lần rê.
//!
//! Cột `Focus(X)` dưới đây cũng đúng cho `Caret(X)`.
//!
//! | nguồn mới \ đang chờ | không có | `Focus(X)` | `Explicit(B)` | khi đang kéo (thêm) |
//! |---|---|---|---|---|
//! | nhấn con trượt/dải (`ThumbPress`) | không có | **huỷ** (trước điểm neo) | **huỷ** | lần kéo cũ bị bỏ, lần mới neo tại chỗ nhấn |
//! | rê khi kéo (`ThumbDrag`) | — | huỷ | huỷ | neo lại nếu độ lệch/hình học đã đổi |
//! | con lăn được nhận (`Wheel`) | không có | huỷ | huỷ | áp; lần rê sau neo lại |
//! | phím cuộn (`Key`, nhấn và lặp) | không có | huỷ | huỷ | áp; lần rê sau neo lại |
//! | focus đổi bằng phím/app (`KeyboardFocus(Y)`) | `Focus(Y)` | `Focus(Y)` | `Focus(Y)` | thực hiện ở khung kế tiếp; lần rê sau neo lại |
//! | gõ vào ô đang focus (`Typed(T)`) | `Caret(T)` | `Caret(T)` | giữ `Explicit(B)` | như hàng trên |
//! | focus đổi bằng chuột (`PointerFocus`) | không có | huỷ | giữ `Explicit(B)` | (nhấn mới đã kết thúc lần kéo) |
//! | `blur` (`Blur`) | không có | huỷ | giữ `Explicit(B)` | như cột trái |
//! | `scroll_into_view(C)` (`ScrollIntoView(C)`) | `Explicit(C)` | `Explicit(C)` | `Explicit(C)` | thực hiện ở khung kế tiếp; lần rê sau neo lại |
//! | focus do modal đặt (`ModalFocus(M)`, lúc chốt khung) | `Focus(M)` | `Focus(M)` | giữ `Explicit(B)` | thực hiện ngay ở khung đó; lần rê sau neo lại |
//! | chốt khung | — | cuộn X nếu X còn focus, rồi xoá | cuộn B nếu B có, rồi xoá | lần rê sau neo lại nếu có cuộn |
//! - **Thanh cuộn** (ADR 0017 H4: lớp vẽ ngoài thứ tự cây): con trượt rộng `controls.scrollbar_width` (6 dp) sát mép
//!   phải, vẽ **sau** mọi hậu duệ của `ScrollView` (đè lên nội dung) và trước vòng focus; chỉ có khi nội dung dài hơn
//!   vùng nhìn và con trượt còn ít nhất một pixel vật lý hành trình trong dải. Màu `outline` (đạt tương phản thành phần
//!   giao diện 3:1), `text_secondary` khi đang nhấn (kéo).
//!   Đầu vào vẽ của nó: `LayoutNode::scroll`, `rect`, `clip`, `WidgetState::pressed`, `StyleProps::disabled`.

use crate::components::kinds::split::SplitAxis;
use crate::engine::display_list::RectPrimitive;
use crate::engine::geometry::{Point, Rect, Size};
use crate::id::WidgetId;
use crate::layout_types::intersect;
use crate::layouts::{LayoutNode, LayoutTree, ScrollInfo, effective_offset};
use crate::painter::{Painter, focus_ring_box};
use crate::runtime::UiRuntime;
use crate::themes::Theme;
use crate::widgets::list;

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
    let thickness = thumb.size.width.min(thumb.size.height);
    painter.rect(RectPrimitive::new(thumb, color).rounded(thickness / 2.0));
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

/// Trả độ lệch trong runtime về độ lệch của `layout` cho mọi `ScrollView` mà layout lại sẽ cho độ lệch khác: khung bỏ các độ
/// lệch mà [`apply_request`] vừa ghi. Chuyển động nhỏ hơn một pixel vật lý đang cộng dồn (xem [`sync_offsets`]) được giữ.
pub(crate) fn restore_offsets(runtime: &mut UiRuntime, layout: &LayoutTree, scale: f32) {
    for node in layout.nodes() {
        let (Some(scroll), Some(stored)) = (node.scroll, runtime.scroll_offset(&node.id)) else {
            continue;
        };
        if effective_offset(stored, scroll.max_offset, scale) != scroll.offset {
            runtime.set_scroll_offset(&node.id, scroll.offset);
        }
    }
}

fn has_area(r: Rect) -> bool {
    r.size.width > 0.0 && r.size.height > 0.0
}

/// `r` dời đi `by`.
fn shifted(mut r: Rect, by: Point) -> Rect {
    r.origin.x += by.x;
    r.origin.y += by.y;
    r
}

/// Dời `moved` thêm `-by` theo trục `axis`: nội dung cuộn thêm `by` thì đích lùi lại chừng đó.
fn scrolled(moved: &mut Point, axis: SplitAxis, by: f32) {
    *moved = axis.shifted(*moved, -by);
}

/// Thứ phải đưa vào tầm nhìn.
struct Goal {
    /// Hộp của đích.
    whole: Rect,
    /// Hộp con trỏ khi đích là ô vừa gõ (ui#100).
    caret: Option<Rect>,
    /// Cuộn cả đích vào dù con trỏ đã thấy trọn.
    refocus: bool,
    /// Con trỏ bị cắt không quá chừng này (dp) thì vẫn là thấy trọn: độ lệch được snap vào pixel vật lý, nên không có nó thì
    /// mỗi phím có thể xin cuộn lại phần lẻ của pixel.
    slack: f32,
}

impl Goal {
    fn of(whole: Rect) -> Self {
        Self {
            whole,
            caret: None,
            refocus: false,
            slack: 0.0,
        }
    }

    /// Phải cuộn thêm bao nhiêu (dp, **ít nhất có thể**) một vùng cuộn đang cuộn `scroll` để đích, đã dời `moved` so với
    /// layout, nằm trong `view`, xét theo trục của vùng. Đích dài hơn `view`: theo con trỏ nếu có; không có con trỏ thì theo
    /// chiều dọc căn đỉnh, theo chiều ngang chỉ cuộn tới khi nó phủ kín `view` (dời hàng hoạt động của một bảng rộng không
    /// kéo bảng về cột đầu). Kết quả giữ độ lệch trong `[0, max_offset]`.
    fn step(&self, scroll: ScrollInfo, view: Rect, moved: Point) -> f32 {
        let axis = scroll.axis;
        let view_len = axis.extent(view.size);
        let gaps = |r: Rect| {
            let start = axis.along(r.origin) + axis.along(moved) - axis.along(view.origin);
            (start, start + axis.extent(r.size) - view_len)
        };
        let fits = axis.extent(self.whole.size) <= view_len;
        let mut target = self.whole;
        if let Some(caret) = self.caret {
            let (start, end) = gaps(caret);
            let shown = start >= -self.slack && end <= self.slack;
            if shown && !(self.refocus && fits) {
                return 0.0;
            }
            if !fits {
                target = caret;
            }
        }
        let (start, end) = gaps(target);
        let longer = axis.extent(target.size) > view_len;
        let need = if axis == SplitAxis::Row && longer {
            start.max(0.0) + end.min(0.0)
        } else if start < 0.0 || longer {
            start
        } else if end > 0.0 {
            end
        } else {
            0.0
        };
        (scroll.offset + need).clamp(0.0, scroll.max_offset) - scroll.offset
    }
}

/// Nút `parent` và các tổ tiên của nó, từ trong ra ngoài.
fn ancestors(nodes: &[LayoutNode], parent: Option<usize>) -> impl Iterator<Item = usize> + '_ {
    std::iter::successors(parent, |&at| nodes[at].parent)
}

/// Mỗi `ScrollView` trong các tổ tiên của đích, bắt đầu từ cha `parent` của nó (từ trong ra ngoài), phải cuộn thêm bao nhiêu
/// để `goal` nằm trong cửa sổ `viewport`. Phép tính chung của [`apply_request`], [`reveal_caret`] và [`can_reveal`]. Hai lượt:
///
/// 1. từ trong ra ngoài, đưa đích vào `rect` của từng `ScrollView`: các vùng ngoài cuộn tới chỗ của đích;
/// 2. từ ngoài vào trong, đưa đích vào phần **còn thấy** của từng `ScrollView` (cắt theo cửa sổ và mọi tổ tiên cắt con, ở độ
///    lệch vừa chọn): vùng ngoài đã cuộn hết mà vùng trong còn thò ra ngoài thì vùng trong phải cuộn thêm (ui#95, ui#100).
///
/// Đích đã nằm trong mọi vùng sau lượt 1 thì lượt 2 không đổi gì. `ScrollView` không còn phần nào thấy được thì giữ lượt 1.
fn solve(
    nodes: &[LayoutNode],
    parent: Option<usize>,
    viewport: Rect,
    goal: &Goal,
) -> Vec<(usize, f32)> {
    let mut steps = Vec::new();
    let mut moved = Point::new(0.0, 0.0);
    for at in ancestors(nodes, parent) {
        if let Some(scroll) = nodes[at].scroll {
            let by = goal.step(scroll, nodes[at].rect, moved);
            scrolled(&mut moved, scroll.axis, by);
            steps.push((at, by));
        }
    }
    let chain: Vec<usize> = ancestors(nodes, parent).collect();
    let mut view = viewport;
    // Phần dời của tổ tiên đang xét, do các `ScrollView` ngoài nó.
    let mut outer = Point::new(0.0, 0.0);
    let mut left = steps.len();
    for &at in chain.iter().rev() {
        let rect = shifted(nodes[at].rect, outer);
        let part = intersect(view, rect);
        if let Some(scroll) = nodes[at].scroll {
            if !has_area(part) {
                break;
            }
            left -= 1;
            let by = steps[left].1;
            let first = ScrollInfo {
                offset: scroll.offset + by,
                ..scroll
            };
            let more = goal.step(first, part, moved);
            steps[left].1 += more;
            scrolled(&mut moved, scroll.axis, more);
            scrolled(&mut outer, scroll.axis, by + more);
        }
        if nodes[at].clips {
            view = part;
        }
    }
    steps
}

/// Phần của nút `index` còn thấy trong cửa sổ `viewport` khi mỗi `ScrollView` tổ tiên cuộn thêm `by(tổ tiên, phần đã dời)`, cắt
/// theo mọi tổ tiên cắt con.
fn shown_after(
    nodes: &[LayoutNode],
    index: usize,
    viewport: Rect,
    mut by: impl FnMut(usize, ScrollInfo, Point) -> f32,
) -> Rect {
    let mut shown = nodes[index].rect;
    let mut moved = Point::new(0.0, 0.0);
    for at in ancestors(nodes, nodes[index].parent) {
        if let Some(scroll) = nodes[at].scroll {
            let step = by(at, scroll, moved);
            scrolled(&mut moved, scroll.axis, step);
            shown.origin = scroll.axis.shifted(shown.origin, -step);
        }
        if nodes[at].clips {
            shown = intersect(shown, nodes[at].rect);
        }
    }
    intersect(shown, viewport)
}

/// Cuộn các `ScrollView` tổ tiên thì nút `index` có hiện ra (một phần) trong cửa sổ `viewport` không (ui#86): thử đúng phép
/// tính của [`apply_request`] ([`solve`]) trên `rect` của nút, cắt theo mọi tổ tiên cắt con. `false` khi nút không có diện
/// tích, không có tổ tiên cuộn được, hoặc bị cắt vì lý do mà cuộn không chữa được. Không đổi gì.
pub(crate) fn can_reveal(nodes: &[LayoutNode], index: usize, viewport: Rect) -> bool {
    let rect = nodes[index].rect;
    if !has_area(rect) {
        return false;
    }
    let goal = Goal::of(rect);
    // Đường thường gặp, không cấp phát: lượt 1 của `solve` đã đưa trọn nút vào thì lượt 2 không đổi gì.
    let first = shown_after(nodes, index, viewport, |at, scroll, moved| {
        goal.step(scroll, nodes[at].rect, moved)
    });
    if first.size == rect.size {
        return true;
    }
    let mut steps = solve(nodes, nodes[index].parent, viewport, &goal).into_iter();
    has_area(shown_after(nodes, index, viewport, |_, _, _| {
        steps.next().map_or(0.0, |(_, by)| by)
    }))
}

/// Ghi độ lệch của [`solve`] vào runtime. `true` nếu có độ lệch nào đổi.
fn scroll_to_goal(
    runtime: &mut UiRuntime,
    layout: &LayoutTree,
    target: &LayoutNode,
    goal: &Goal,
) -> bool {
    let nodes = layout.nodes();
    // Cửa sổ là `rect` của gốc, như ở chỉ mục input.
    let mut moved = false;
    for (at, by) in solve(nodes, target.parent, nodes[0].rect, goal) {
        if let Some(scroll) = nodes[at].scroll
            && by != 0.0
        {
            runtime.set_scroll_offset(&nodes[at].id, scroll.offset + by);
            moved = true;
        }
    }
    moved
}

/// `target` có nằm trong một `ScrollView` cuộn được không.
pub(crate) fn has_scroller(layout: &LayoutTree, target: &WidgetId) -> bool {
    let nodes = layout.nodes();
    let parent = layout.get(target).and_then(|node| node.parent);
    ancestors(nodes, parent).any(|at| {
        nodes[at]
            .scroll
            .is_some_and(|scroll| scroll.max_offset > 0.0)
    })
}

/// Giữ dòng con trỏ của ô vừa gõ `target` trong tầm nhìn (quy tắc 2b, ui#100): con trỏ `caret` (hộp trên `layout`) đã thấy trọn
/// thì không cuộn, trừ khi `refocus`; không thì cuộn cả hộp vòng focus của ô vào, ô cao hơn vùng nhìn thì chỉ dòng con trỏ.
/// `true` nếu có độ lệch nào đổi (layout phải tính lại).
pub(crate) fn reveal_caret(
    runtime: &mut UiRuntime,
    layout: &LayoutTree,
    (theme, scale): (&Theme, f32),
    (target, caret): (&WidgetId, Option<Rect>),
    refocus: bool,
) -> bool {
    let Some(node) = layout.get(target) else {
        return false;
    };
    // Dọc thì cắt theo vùng nội dung; ngang thì kẹp vào đó: con trỏ sau khoảng trắng treo cuối dòng nằm ngoài vùng nội dung
    // theo chiều ngang mà ô vẫn phải theo được trong `ScrollRow`.
    let inside = |caret: Rect| {
        let content = node.content;
        let last = content.origin.x + (content.size.width - caret.size.width).max(0.0);
        let column = Rect::new(
            Point::new(caret.origin.x, content.origin.y),
            Size::new(caret.size.width, content.size.height),
        );
        let mut shown = intersect(column, caret);
        shown.origin.x = shown.origin.x.max(content.origin.x).min(last);
        shown
    };
    let goal = Goal {
        whole: focus_ring_box(node.rect, theme, scale),
        caret: caret.map(inside).filter(|&caret| has_area(caret)),
        refocus,
        slack: 0.5 / scale,
    };
    scroll_to_goal(runtime, layout, node, &goal)
}

/// Thực hiện yêu cầu "cuộn vào tầm nhìn" đang chờ (nếu có) trên `layout` của khung vừa tính: mỗi `ScrollView` tổ
/// tiên của đích cuộn **ít nhất có thể** để hộp của đích nằm trong phần thấy được của nó ([`solve`]; đích cao hơn vùng nhìn
/// thì căn đỉnh), kẹp vào `[0, max_offset]`. Trả `true` nếu có độ lệch nào đổi (layout phải tính lại). Đích không có
/// trong `layout` thì yêu cầu bị bỏ; yêu cầu do focus sinh ra mà đích đã mất focus cũng bị bỏ (`UiRuntime::take_scroll_request`).
///
/// "Hộp của đích" là hộp **sẽ được vẽ**: đích đang giữ focus (mọi yêu cầu do focus, và `scroll_into_view` tới widget
/// đang focus) thì là hộp vòng focus (`painter::focus_ring_box`: `rect` nới bằng độ dày vòng, snap), vì vòng được vẽ dưới
/// clip của tổ tiên và căn theo `rect` sẽ cắt mất cạnh vòng nằm sát mép (Codex u7-r4 #3); widget không focus thì là
/// `rect`. Phần vòng nằm ngoài giới hạn cuộn (đích ở sát đầu/cuối nội dung) không thể đưa vào được.
///
/// Ngoại lệ: đích là một danh sách (`ListView`, U-LIST) đang giữ focus thì hộp là **hàng hoạt động** của nó
/// (`list::active_row`, hộp `list::ring_box`: chính `rect` của hàng, vì vòng của danh sách vẽ bên trong hàng), cùng hàm với
/// vòng đã vẽ; danh sách không tự cuộn, dời mục hoạt động chỉ báo `ScrollIntent::KeyboardFocus(danh sách)`. Danh sách chưa có
/// hàng hoạt động (rỗng) thì dùng hộp vòng focus của chính node.
pub(crate) fn apply_request(
    runtime: &mut UiRuntime,
    layout: &LayoutTree,
    theme: &Theme,
    scale: f32,
) -> bool {
    let Some(target) = runtime.take_scroll_request() else {
        return false;
    };
    let Some(node) = layout.get(&target) else {
        return false;
    };
    let rect = if runtime.focused() == Some(&target) {
        // Danh sách: hộp là hàng hoạt động (cùng hàm với vòng focus đã vẽ, `list::active_row`/`ring_box`), không phải cả
        // danh sách (cao hàng nghìn dp).
        match list::active_row(layout, node, runtime, scale) {
            Some(row) => list::ring_box(row),
            None => focus_ring_box(node.rect, theme, scale),
        }
    } else {
        node.rect
    };
    scroll_to_goal(runtime, layout, node, &Goal::of(rect))
}
