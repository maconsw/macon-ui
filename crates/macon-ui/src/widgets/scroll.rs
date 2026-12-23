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
//!    tự động, lời gọi sau cùng thắng theo thứ tự gọi. Focus lại widget **đang** giữ focus (Tab, `UiCx::focus*`) và gõ vào
//!    ô nhập đang focus chỉ báo `Focus(đích)` khi đích đã cuộn khuất ở khung hiện tại (ui#95).
//! 3. **Focus đổi bằng chuột** và **`blur`** chỉ huỷ `Focus(_)`; `Explicit` giữ nguyên (không phải thao tác cuộn).
//!
//!    **(3b) Focus do modal đặt** (U-OVERLAY: widget ban đầu khi modal mở, đích trả về khi modal đóng; báo lúc chốt
//!    khung, sau focus đang chờ, và chỉ khi widget đó còn giữ focus) thay `None` và `Focus(_)` bằng `Focus(đích)`:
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
//! | nguồn mới \ đang chờ | không có | `Focus(X)` | `Explicit(B)` | khi đang kéo (thêm) |
//! |---|---|---|---|---|
//! | nhấn con trượt/dải (`ThumbPress`) | không có | **huỷ** (trước điểm neo) | **huỷ** | lần kéo cũ bị bỏ, lần mới neo tại chỗ nhấn |
//! | rê khi kéo (`ThumbDrag`) | — | huỷ | huỷ | neo lại nếu độ lệch/hình học đã đổi |
//! | con lăn được nhận (`Wheel`) | không có | huỷ | huỷ | áp; lần rê sau neo lại |
//! | phím cuộn (`Key`, nhấn và lặp) | không có | huỷ | huỷ | áp; lần rê sau neo lại |
//! | focus đổi bằng phím/app (`KeyboardFocus(Y)`) | `Focus(Y)` | `Focus(Y)` | `Focus(Y)` | thực hiện ở khung kế tiếp; lần rê sau neo lại |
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
use crate::engine::geometry::Rect;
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

/// Độ lệch của vùng cuộn có vùng nhìn `view` sau khi cuộn **ít nhất có thể** để `target` nằm trong `view`, kẹp vào
/// `[0, max_offset]`. Phép tính chung của [`apply_request`] và [`can_reveal`].
///
/// `target` dài hơn vùng nhìn: theo chiều dọc thì căn đỉnh; theo chiều ngang thì chỉ cuộn tới khi nó phủ kín vùng nhìn, nên dời hàng
/// hoạt động của một bảng rộng không kéo bảng về cột đầu.
fn revealing_offset(scroll: ScrollInfo, view: Rect, target: Rect) -> f32 {
    let axis = scroll.axis;
    let (view_len, target_len) = (axis.extent(view.size), axis.extent(target.size));
    let top_gap = axis.along(target.origin) - axis.along(view.origin);
    let bottom_gap =
        (axis.along(target.origin) + target_len) - (axis.along(view.origin) + view_len);
    let need = if axis == SplitAxis::Row && target_len > view_len {
        top_gap.max(0.0) + bottom_gap.min(0.0)
    } else if top_gap < 0.0 || target_len > view_len {
        top_gap
    } else if bottom_gap > 0.0 {
        bottom_gap
    } else {
        0.0
    };
    (scroll.offset + need).clamp(0.0, scroll.max_offset)
}

/// Vùng nhìn của vùng cuộn thứ `at` (trục `axis`) dùng để cuộn một đích vào: `rect` của nó, và khi nó là vùng cuộn **ngoài cùng
/// trên trục đó** (không tổ tiên nào cuộn cùng trục để dời nó) thì chỉ phần không bị tổ tiên cắt và nằm trong cửa sổ `viewport`
/// (ui#95). Vùng cuộn nằm hẳn ngoài phần đó (theo `axis`) thì vẫn là `rect`: cuộn cách nào cũng không thấy.
fn reveal_view(nodes: &[LayoutNode], at: usize, axis: SplitAxis, viewport: Rect) -> Rect {
    let node = &nodes[at];
    let up = |&i: &usize| nodes[i].parent;
    let nested = std::iter::successors(node.parent, up)
        .any(|i| nodes[i].scroll.is_some_and(|outer| outer.axis == axis));
    if nested {
        return node.rect;
    }
    let shown = intersect(node.rect, viewport);
    let shown = node.clip.map_or(shown, |clip| intersect(shown, clip));
    if axis.extent(shown.size) > 0.0 {
        shown
    } else {
        node.rect
    }
}

fn has_area(r: Rect) -> bool {
    r.size.width > 0.0 && r.size.height > 0.0
}

/// Cuộn các `ScrollView` tổ tiên thì nút `index` có hiện ra (một phần) trong cửa sổ `viewport` không (ui#86): thử đúng các
/// bước của [`apply_request`] trên `rect` của nút, cắt theo mọi tổ tiên cắt con. `false` khi nút không có diện tích, không
/// có tổ tiên cuộn được, hoặc bị cắt vì lý do mà cuộn không chữa được. Không đổi gì.
pub(crate) fn can_reveal(nodes: &[LayoutNode], index: usize, viewport: Rect) -> bool {
    let mut target = nodes[index].rect;
    // Phần của `target` còn lại sau các phép cắt đã qua; dời cùng nó.
    let mut shown = target;
    let mut current = nodes[index].parent;
    while let Some(at) = current {
        let ancestor = &nodes[at];
        if !has_area(shown) {
            return false;
        }
        if let Some(scroll) = ancestor.scroll {
            let view = reveal_view(nodes, at, scroll.axis, viewport);
            let by = revealing_offset(scroll, view, target) - scroll.offset;
            target.origin = scroll.axis.shifted(target.origin, -by);
            shown.origin = scroll.axis.shifted(shown.origin, -by);
        }
        if ancestor.clips {
            shown = intersect(shown, ancestor.rect);
        }
        current = ancestor.parent;
    }
    has_area(shown) && has_area(intersect(shown, viewport))
}

/// Thực hiện yêu cầu "cuộn vào tầm nhìn" đang chờ (nếu có) trên `layout` của khung vừa tính: với mỗi `ScrollView` tổ
/// tiên của đích, từ trong ra ngoài, cuộn **ít nhất có thể** để hộp của đích nằm trong vùng nhìn của nó
/// ([`reveal_view`]; đích cao hơn vùng nhìn thì căn đỉnh), kẹp vào `[0, max_offset]`; rồi dời hộp theo phần đã cuộn để tính tiếp cho tổ tiên ngoài
/// hơn. Trả `true` nếu có độ lệch nào đổi (layout phải tính lại). Đích không có trong `layout` thì yêu cầu bị bỏ; yêu
/// cầu do focus sinh ra mà đích đã mất focus cũng bị bỏ (`UiRuntime::take_scroll_request`).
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
    let nodes = layout.nodes();
    // Cửa sổ là `rect` của gốc, như ở chỉ mục input.
    let viewport = nodes[0].rect;
    let mut rect = if runtime.focused() == Some(&target) {
        // Danh sách: hộp là hàng hoạt động (cùng hàm với vòng focus đã vẽ, `list::active_row`/`ring_box`), không phải cả
        // danh sách (cao hàng nghìn dp).
        match list::active_row(layout, node, runtime, scale) {
            Some(row) => list::ring_box(row),
            None => focus_ring_box(node.rect, theme, scale),
        }
    } else {
        node.rect
    };
    let mut moved = false;
    let mut current = node.parent;
    while let Some(index) = current {
        let ancestor = &nodes[index];
        if let Some(scroll) = ancestor.scroll {
            let view = reveal_view(nodes, index, scroll.axis, viewport);
            let target_offset = revealing_offset(scroll, view, rect);
            let applied = target_offset - scroll.offset;
            if applied != 0.0 {
                runtime.set_scroll_offset(&ancestor.id, target_offset);
                rect.origin = scroll.axis.shifted(rect.origin, -applied);
                moved = true;
            }
        }
        current = ancestor.parent;
    }
    moved
}
