//! `Modal`: lớp phủ bẫy focus (hộp xác nhận, bảng lệnh). U-OVERLAY.
//!
//! # Cấu trúc
//!
//! [`Element::modal`] dựng một nút `modal` có **đúng một con** là nội dung. Đặt nó làm con **cuối** của một
//! `Stack` (thường là gốc): thứ tự vẽ là thứ tự duyệt trước nên modal nằm trên mọi anh em đứng trước.
//!
//! - **Layout.** Nút `modal` đầy vùng nội dung của `Stack` cha (`Length::Fill` hai trục) và đặt nội dung theo
//!   [`Placement`]: `Center` căn giữa hai trục, `TopCenter { offset }` căn giữa ngang và cách mép trên
//!   `offset` dp (đặt bằng `align`, `justify` và `padding` trên nút `modal`). Luật layout riêng duy nhất: nội dung bị
//!   **kẹp vào vùng phủ**, nên `offset` lớn hơn chỗ trống chỉ đưa nội dung xuống sát mép dưới chứ không ra ngoài;
//!   offset cũng không lấn vào cỡ của nội dung: nội dung cao `Fill` không thấp hơn chiều cao tự nhiên của nó.
//!   Chiều rộng của nội dung đặt bằng [`Modal::width`] (mặc định: chiều rộng của chính nội dung). Nút `modal`
//!   không có padding mặc định: nội dung (`Fixed`) rộng hoặc cao hơn cửa sổ thì bám mép trái/trên và tràn về
//!   phải/dưới; widget của nó nằm hoàn toàn ngoài cửa sổ thì không bấm được, không focus được. `Fill` là đầy chiều
//!   rộng của vùng phủ.
//! - **Vẽ** (ở vị trí của nút trong cây, sau mọi thứ đứng trước nó):
//!   1. nền mờ `scrim` phủ cả vùng của lớp phủ (khi [`Modal::scrim`] là `true`, mặc định);
//!   2. khung của nội dung: nền `surface`, viền `outline`, bo góc `radius.large`; vẽ ngay dưới nội dung. Đặt
//!      `.surface(..)`, `.border(..)` hoặc `.radius(..)` trên chính phần tử trả về từ `Element::modal` để đổi.
//! - **Padding và clip.** Modal **không** thêm padding cho nội dung (không có token nào cho khoảng đệm hộp thoại, và
//!   padding thuộc về nội dung): đặt `padding` trên nội dung. Đừng dùng `Panel` làm gốc nội dung: nó tự vẽ nền với
//!   bán kính `radius.medium` và sẽ hở góc trên khung bo `radius.large`. Clip vuông: engine chưa có clip bo góc
//!   (E5-CLIP-R), nên nội dung không bị cắt theo góc bo.
//! - **Id.** Nội dung là con trực tiếp của nút `modal`, không có lớp bọc nào, nên đường dẫn id nối như mọi cha
//!   con: modal có khóa `dialog`, nội dung là `Column` có khóa `body`, nút trong đó có khóa `ok` thì id của nút là
//!   `WidgetId::from_keys(["dialog", "body", "ok"])` (chưa kể các tổ tiên phía trên modal). Đặt `with_key` cho
//!   modal và cho các cha của widget mà app muốn tham chiếu (focus, test).
//!
//! # Hành vi (cài ở `crate::dispatch` và `crate::runtime`)
//!
//! - **Chặn lớp dưới.** Khi có modal, mọi hit-test (hover, nhấn, nhấp) chỉ xét cây con của modal **trên cùng**
//!   (modal đứng sau cùng theo thứ tự duyệt trước). Widget bên dưới không nhận hover, nhấp, hay focus, kể cả
//!   `UiCx::focus`. Nhấn rồi nhả lên scrim (vùng của modal ngoài nội dung) phát `on_dismiss`; nhấp vào chỗ trống
//!   của nội dung thì không làm gì. Phần chặn này không phụ thuộc [`Modal::scrim`]: `scrim(false)` chỉ bỏ nền mờ.
//! - **Phạm vi focus.** Tab/Shift+Tab chỉ vòng trong cây con của modal trên cùng.
//! - **Mở.** Khi modal xuất hiện ở một khung, widget đang focus được **lưu lại** (ngăn xếp trong `UiRuntime`) và
//!   focus chuyển sang [`Modal::initial_focus`], không có (hoặc không tìm thấy, hoặc không focus được) thì sang
//!   widget focus được đầu tiên trong modal; không có widget nào thì không ai giữ focus. Chỉ modal **trên cùng** (theo
//!   cây, không theo thứ tự mở) nhận focus: modal mở sau nhưng đứng trước trong cây nằm dưới, không lấy focus của
//!   modal trên; nó nhận focus khi modal trên đóng.
//! - **Nút `modal` không nhận focus.** `.focusable(true)` trên phần tử trả về từ `Element::modal` không có tác dụng:
//!   modal là phạm vi focus, không phải điểm dừng của Tab và không phải đích focus ban đầu. Focus chỉ vào widget trong
//!   nội dung; modal không có widget focus được nào thì không ai giữ focus (không "tự nhận").
//! - **Vô hiệu** (`.disabled(true)` trên phần tử trả về từ `Element::modal`): modal vẫn chặn phần bên dưới và vẫn giữ
//!   phạm vi focus, nhưng không phát `on_dismiss` ở đường nào (nhấp scrim, Esc; Esc vẫn bị nuốt). Scrim, nền và viền
//!   của khung mờ theo alpha vô hiệu như mọi widget (`crate::paint`). Như `Panel`, vô hiệu không lan xuống nội dung:
//!   nút trong modal vô hiệu vẫn bấm được trừ khi chính nó vô hiệu.
//! - **Đóng.** Khi modal trên cùng biến mất (hoặc bị đặt lại) ở một khung, focus **trả về** tầng ngay dưới nó theo
//!   cây: widget giữ focus lần cuối khi tầng đó ở trên cùng, nếu nó còn focus được trong phạm vi mới; không thì widget
//!   ban đầu của modal ngay dưới, hoặc không ai giữ focus nếu bên dưới là nền. Đích trả đi theo **tầng**, không theo
//!   modal: thay modal bằng modal khác trong cùng khung thì modal mới trả về đúng nơi modal cũ sẽ trả; đổi chỗ hai modal
//!   thì modal lên trên cùng nhận lại focus nó đã có. Widget đích rời cây thì bị quên ngay (cùng id quay lại cũng không
//!   được trả); widget đích vô hiệu hay bị ẩn thì được kiểm lúc trả. `UiCx::focus` chờ sẵn thắng focus trả về.
//! - **Esc** đi theo thứ tự phím bình thường: `Ui::on_key`, rồi widget đang focus nếu nó giữ Esc
//!   ([`KeyCapture::escape`](crate::components::KeyCapture)); chỉ khi không ai dùng, Esc mới phát `on_dismiss` của
//!   modal trên cùng (và bị nuốt kể cả khi modal không có `on_dismiss`, để Esc không lọt xuống phần bên dưới).
//!
//!   **Yêu cầu cho U8b** (chưa có `TextInput` trong crate này): khi U8b thêm `TextInput`, nó phải khai
//!   `KeyCapture::escape` chỉ khi thật sự dùng Esc (ví dụ khi có handler hủy do app đặt), để một ô nhập không có
//!   handler hủy không nuốt Esc của modal chứa nó.
//!
//! - **Modal không có vùng với tới được** (rect rỗng sau layout, ví dụ `.width(Length::Fixed(0.0))` hay
//!   `.height(Length::Fixed(0.0))` trên phần tử trả về từ `Element::modal`; hoặc nằm hoàn toàn ngoài cửa sổ hay bị clip
//!   hết: `reachable_rect` của nó rỗng) **vẫn là phạm vi input**, vẫn chặn nền. Lý do (ưu tiên an toàn): người dùng không
//!   được tương tác với nền khi có modal đang mở mà họ không thấy. **Mọi hậu duệ** của nó bị chỉ mục input cắt theo vùng
//!   rỗng đó, kể cả nội dung `Fixed` tràn ra ngoài rect của modal vào cửa sổ (layout không cắt con của modal, nên nội dung
//!   như thế vẫn được **vẽ**): không ai nhận focus (focus rơi về không ai, Tab không lọt ra nền), hit-test không trúng gì,
//!   `interactive_ids` rỗng; Esc vẫn phát `on_dismiss` và đóng nó, rồi focus trả về nền. Đừng ép modal về cỡ 0 để "ẩn" nó:
//!   bỏ nó khỏi cây.
//! - **Con lăn.** Modal mở thì `ScrollView` (và thanh tab) bên dưới không bao giờ nhận con lăn hay bị kéo thanh cuộn:
//!   lần leo tìm đích dừng ở nút `modal`. Con lăn không widget nào nhận (kể cả con lăn trên nền dưới modal) vẫn được
//!   chuyển tiếp tới app như mọi sự kiện chưa xử lý, không đích; modal không nuốt nó.
//!
//! Chưa có: hoạt ảnh mở/đóng, engine chưa có clip bo góc.

use crate::components::{BorderRole, Element, ElementKind, SurfaceRole};
use crate::engine::display_list::RectPrimitive;
use crate::id::Key;
use crate::layouts::{Align, Insets, Justify, LayoutNode, Length};
use crate::paint::{NodeCtx, Painter, corner_radius, has_area};

/// Experimental: Vị trí của nội dung modal trong vùng của lớp phủ.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Placement {
    /// Giữa vùng phủ (hộp xác nhận).
    Center,
    /// Giữa theo chiều ngang, cách mép trên `offset` dp (bảng lệnh).
    TopCenter {
        /// Khoảng cách tới mép trên (dp); giá trị không hợp lệ (âm, NaN, vô hạn) coi là 0. Lớn hơn chỗ trống thì nội
        /// dung bám mép dưới của vùng phủ: nội dung không bao giờ bị đẩy ra ngoài. Nội dung cao `Fill` đầy phần dưới
        /// offset nhưng không thấp hơn chiều cao tự nhiên của nó: offset không bao giờ ép nội dung về 0.
        offset: f32,
    },
}

/// Experimental: Mô tả một lớp phủ bẫy focus; dựng bằng builder rồi đưa vào [`Element::modal`].
///
/// Xem tài liệu module về cấu trúc và hành vi.
#[derive(Debug, Clone, PartialEq)]
pub struct Modal<Msg> {
    content: Box<Element<Msg>>,
    on_dismiss: Option<Msg>,
    placement: Placement,
    width: Option<Length>,
    scrim: bool,
    initial_focus: Option<Key>,
}

impl<Msg> Modal<Msg> {
    /// Experimental: Modal với `content`: giữa vùng phủ, có scrim, không `on_dismiss`, rộng theo nội dung.
    pub fn new(content: Element<Msg>) -> Self {
        Self {
            content: Box::new(content),
            on_dismiss: None,
            placement: Placement::Center,
            width: None,
            scrim: true,
            initial_focus: None,
        }
    }

    /// Experimental: Thông điệp phát ra khi người dùng nhấp lên scrim hoặc nhấn Esc.
    #[must_use]
    pub fn on_dismiss(mut self, m: Msg) -> Self {
        self.on_dismiss = Some(m);
        self
    }

    /// Experimental: Vị trí của nội dung (mặc định [`Placement::Center`]).
    #[must_use]
    pub fn placement(mut self, p: Placement) -> Self {
        self.placement = p;
        self
    }

    /// Experimental: Chiều rộng của nội dung. Gọi hàm này thay chiều rộng mà nội dung tự đặt; không gọi thì giữ
    /// chiều rộng của nội dung (`Hug` nếu nó không đặt).
    #[must_use]
    pub fn width(mut self, w: Length) -> Self {
        self.width = Some(w);
        self
    }

    /// Experimental: Vẽ nền mờ `scrim` hay không (mặc định có). Lớp phủ chặn phần bên dưới trong cả hai trường hợp.
    #[must_use]
    pub fn scrim(mut self, yes: bool) -> Self {
        self.scrim = yes;
        self
    }

    /// Experimental: Khóa của widget (trong nội dung) nhận focus khi modal mở.
    ///
    /// Khóa chỉ được tra **trong cây con của chính modal này** (widget cùng khóa ở nền hay ở modal khác không bao giờ
    /// khớp). Khóa chỉ cần duy nhất giữa các con cùng cha, nên trong một modal có thể có nhiều widget focus được cùng
    /// khóa; khi đó chọn khớp **nông nhất** (ít tổ tiên nhất), cùng độ sâu thì khớp **sớm nhất** theo thứ tự cây. Muốn
    /// chỉ đích chính xác thì đặt khóa duy nhất trong modal. Không có khớp (hoặc khớp nhưng không focus được) thì
    /// focus vào widget focus được đầu tiên của modal.
    #[must_use]
    pub fn initial_focus(mut self, key: impl Into<Key>) -> Self {
        self.initial_focus = Some(key.into());
        self
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Lớp phủ bẫy focus (xem [`Modal`] và tài liệu của module `widgets::modal`). Đặt làm con
    /// **cuối** của một `Stack` (thường là gốc).
    pub fn modal(m: Modal<Msg>) -> Self {
        let Modal {
            content,
            on_dismiss,
            placement,
            width,
            scrim,
            initial_focus,
        } = m;
        let content = match width {
            Some(w) => content.width(w),
            None => *content,
        };
        let overlay = Self::new(ElementKind::Modal {
            on_dismiss,
            placement,
            scrim,
            initial_focus,
        })
        .with_child(content)
        .fill()
        .align(Align::Center);
        match placement {
            Placement::Center => overlay.justify(Justify::Center),
            Placement::TopCenter { offset } => overlay
                .justify(Justify::Start)
                .padding(Insets::new(offset, 0.0, 0.0, 0.0)),
        }
    }
}

/// Vẽ lớp phủ: scrim phủ `ctx.node.rect`, rồi khung của nội dung (`content`: nút layout của con đầu, nếu có).
/// Trả về vai trò nền của khung để làm nền gần nhất của nội dung (`None` nếu không vẽ khung). Vô hiệu: mọi màu
/// (scrim, nền, viền) mờ theo `Painter::fade`; vai trò nền trả về vẫn là vai trò gốc (như `panel::paint_surface`).
pub(crate) fn paint(
    painter: &mut Painter<'_>,
    ctx: &NodeCtx<'_>,
    scrim: bool,
    content: Option<&LayoutNode>,
) -> Option<SurfaceRole> {
    let theme = painter.theme;
    let disabled = ctx.style.disabled;
    if scrim && has_area(ctx.node.rect) {
        painter.rect(RectPrimitive::new(
            ctx.node.rect,
            painter.fade(theme.colors.scrim, disabled),
        ));
    }
    let content = content.filter(|c| has_area(c.rect))?;
    let surface = match ctx.style.surface {
        SurfaceRole::None => SurfaceRole::Surface,
        role => role,
    };
    let fill = painter.fade(painter.surface_color(surface)?, disabled);
    let border = painter
        .border_of(match ctx.style.border {
            BorderRole::None => BorderRole::Outline,
            role => role,
        })
        .map(|(width, color)| (width, painter.fade(color, disabled)));
    let mut frame = RectPrimitive::new(content.rect, fill)
        .rounded(corner_radius(ctx.style, theme.radius.large));
    if let Some((width, color)) = border {
        frame = frame.bordered(width, color);
    }
    painter.rect(frame);
    Some(surface)
}
