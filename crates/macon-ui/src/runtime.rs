//! Lõi runtime của UI (experimental).
//!
//! # Quy tắc định danh và reconcile
//! 1. Phần tử gốc có id `WidgetId::root()` (khóa của gốc, nếu có, bị bỏ qua).
//! 2. Con có `key` được định danh theo `(đường dẫn cha, key)`: đổi chỗ trong cùng cha KHÔNG đổi id nên
//!    state được giữ.
//! 3. Con không `key` được định danh theo `(đường dẫn cha, chỉ số trong các anh em không key)`: chèn hay
//!    xóa một anh em không key làm trượt id của các anh em không key đứng sau (state trượt theo vị trí).
//!    Anh em có key không được đếm vào chỉ số này.
//! 4. Id gồm cả đường dẫn cha: nếu cha không key bị trượt vị trí thì cả cây con của nó đổi id. Muốn state
//!    của cả cây con sống sót khi đổi chỗ, đặt `key` cho cha.
//! 5. Widget đổi loại tại cùng id bị đặt lại state, và TOÀN BỘ cây con của nó cũng bị đặt lại (kể cả con
//!    có cùng id và cùng loại), như khi cha bị dựng lại từ đầu. Chủ capture nằm trong cây con đó bị hủy.
//! 6. Hai con cùng cha trùng `key` là lỗi có kiểu [`ReconcileError::DuplicateKey`] (không panic) và
//!    runtime giữ nguyên state cũ. Ngược lại hai nhánh khác nhau được cùng `key` (id vẫn khác nhau vì đường dẫn cha
//!    khác); nơi nào tra widget theo MỘT khóa (như `Modal::initial_focus`) thì tự quy định phạm vi và cách chọn
//!    khi khớp nhiều, không dựa vào thứ tự cây một cách ngầm định.
//!
//! Module này KHÔNG có layout, vẽ hay dựng `DisplayList`. Khi U5 thêm chỗ dựng `DisplayList`: chủ dự án
//! yêu cầu CHƯA áp dụng tối ưu "bỏ qua `draw` nếu `DisplayList` giống khung trước" ở Beta.

use crate::app::UiCx;
use crate::components::Element;
use crate::engine::input::{Key as InputKey, Modifiers};
use crate::engine::platform::PlatformEvent;
use crate::id::{Key, WidgetId};
use crate::themes::Theme;
use crate::widgets::scroll::{PendingScroll, ScrollIntent};
use std::collections::HashSet;
use std::fmt;

/// Experimental: Lỗi khi dựng cây id/reconcile.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ReconcileError {
    /// Hai con của cùng một cha có cùng `key`.
    DuplicateKey {
        /// Id của cha chứa các con trùng khóa.
        parent: WidgetId,
        /// Khóa bị trùng.
        key: Key,
    },
}

impl fmt::Display for ReconcileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateKey { parent, key } => {
                write!(f, "khóa `{}` trùng trong cùng cha {parent}", key.as_str())
            }
        }
    }
}

impl std::error::Error for ReconcileError {}

/// Experimental: Một widget trong cây sau khi gán id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedWidget {
    /// Id ổn định.
    pub id: WidgetId,
    /// Tên loại widget (`ElementKind::tag`).
    pub tag: &'static str,
}

/// Experimental: Gán `WidgetId` cho mọi phần tử của cây theo thứ tự duyệt trước (cha trước con, con
/// theo thứ tự), áp dụng quy tắc ở đầu module. Bước duyệt này dùng ngăn xếp tường minh nên không đệ quy.
///
/// Giới hạn thực tế: mỗi `WidgetId` mang cả đường dẫn nên chi phí tăng theo bình phương độ sâu (khoảng
/// 1,5 s ở debug cho 3000 tầng lồng nhau), và `Clone`/`Drop`/`PartialEq`/`Debug` của `Element` là đệ quy
/// nên cây sâu cỡ hàng chục nghìn tầng có thể tràn ngăn xếp ở chỗ khác. Beta chỉ hỗ trợ cây sâu vài
/// trăm tầng; giao diện thật nông hơn nhiều.
pub fn resolve_ids<Msg>(root: &Element<Msg>) -> Result<Vec<ResolvedWidget>, ReconcileError> {
    Ok(resolve_elements(root)?
        .into_iter()
        .map(|(id, element)| ResolvedWidget {
            id,
            tag: element.tag(),
        })
        .collect())
}

/// Như [`resolve_ids`] nhưng giữ cả phần tử của mỗi id (cùng thứ tự duyệt trước); `dispatch` dựng chỉ mục
/// input từ đây để id có đúng một nơi định nghĩa.
pub(crate) fn resolve_elements<Msg>(
    root: &Element<Msg>,
) -> Result<Vec<(WidgetId, &Element<Msg>)>, ReconcileError> {
    let mut out = Vec::new();
    let mut stack = vec![(root, WidgetId::root())];
    while let Some((element, id)) = stack.pop() {
        out.push((id.clone(), element));
        let mut seen: HashSet<&Key> = HashSet::new();
        let mut unkeyed = 0usize;
        let mut children = Vec::with_capacity(element.children().len());
        for child in element.children() {
            let child_id = match child.key() {
                Some(key) => {
                    if !seen.insert(key) {
                        return Err(ReconcileError::DuplicateKey {
                            parent: id,
                            key: key.clone(),
                        });
                    }
                    id.keyed_child(key.clone())
                }
                None => {
                    unkeyed += 1;
                    id.positional_child(unkeyed - 1)
                }
            };
            children.push((child, child_id));
        }
        stack.extend(children.into_iter().rev());
    }
    Ok(out)
}

/// Experimental: State riêng của widget do runtime giữ theo `WidgetId` (không nằm trong `Element`).
///
/// Có `scroll_offset`, hover/press/focus (U6), vùng con đang hover (U-TABS), state soạn thảo và độ lệch cuộn ngang của ô
/// nhập văn bản (U8b).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct WidgetState {
    /// Độ lệch cuộn (dp) của `ScrollView`; với `TabBar` là độ lệch cuộn ngang của dải tab.
    pub scroll_offset: f32,
    /// Con trỏ đang ở trên widget.
    pub hovered: bool,
    /// Widget đang bị nhấn.
    pub pressed: bool,
    /// Widget đang giữ focus bàn phím (cùng giá trị với [`UiRuntime::focused`]).
    pub focused: bool,
    /// Vùng con đang được con trỏ trỏ tới, khi widget đang hover: với `TabBar` là chỉ số tab dưới con trỏ (lớp
    /// hover và nút đóng của tab đó). `None` khi không hover, khi con trỏ ở chỗ không phải tab (nút cuộn) và với
    /// mọi widget không có vùng con.
    pub hover_part: Option<usize>,
    /// State soạn thảo (chuỗi, con trỏ, vùng chọn, preedit) của `TextInput`; `None` với mọi widget khác. Chuỗi được đồng
    /// bộ với `value` của cây mỗi lần `view` được dựng lại (xem [`crate::widgets::text_input`]).
    pub edit: Option<crate::text_edit::TextEditState>,
    /// Độ lệch cuộn ngang (dp) của chữ trong `TextInput` ở lần vẽ cuối (giữ con trỏ trong vùng nhìn); 0 với widget khác.
    pub text_scroll_x: f32,
    /// Hàng hoạt động của `list` (khoá của hàng, có thể là tiêu đề nhóm): hàng mà bàn phím đang trỏ tới và vòng focus vẽ
    /// quanh. Tách khỏi mục **chọn** (`ListItem::selected`, do app giữ). Giá trị đã chốt luôn trỏ vào một hàng đang có
    /// (`dispatch::settle_active`); `None` với widget không phải danh sách hoặc danh sách rỗng. Chỉ `set_active_item` đổi
    /// nó (H5).
    pub active_item: Option<Key>,
}

/// Experimental: Kết quả của [`Ui::on_platform_event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EventFlow {
    /// App không xử lý sự kiện: `UiApp` làm theo hành vi mặc định (ví dụ `CloseRequested` thì thoát).
    Continue,
    /// App đã xử lý xong: `UiApp` không làm gì thêm (ví dụ `CloseRequested` thì KHÔNG thoát).
    Handled,
}

/// Experimental: Một lần nhấn phím, như [`Ui::on_key`] nhận được.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct KeyPress {
    /// Phím.
    pub key: InputKey,
    /// Phím bổ trợ đang giữ.
    pub modifiers: Modifiers,
    /// `true` nếu là lần lặp do giữ phím.
    pub repeat: bool,
}

impl KeyPress {
    /// Experimental: Lần nhấn `key` với `modifiers`.
    pub fn new(key: InputKey, modifiers: Modifiers, repeat: bool) -> Self {
        Self {
            key,
            modifiers,
            repeat,
        }
    }
}

/// Experimental: Mô hình ứng dụng kiểu Elm (tên tạm): trạng thái ứng dụng nằm trong `self`, widget phát
/// `Msg`, `update` đổi trạng thái, `view` dựng lại toàn bộ cây mô tả từ trạng thái.
///
/// `view` phải là hàm thuần của trạng thái (không I/O, không phụ thuộc thời gian); state riêng của widget
/// (cuộn, hover...) KHÔNG nằm ở đây mà ở [`UiRuntime`]. Chạy trên vòng lặp của engine bằng
/// [`run`](crate::app::run) hoặc [`UiApp`](crate::app::UiApp).
///
/// Các method có cài đặt mặc định (`theme`, `on_message`, `on_platform_event`, `on_key`) có thể thêm sau mà
/// không phá app đã có.
pub trait Ui {
    /// Thông điệp widget có thể phát ra.
    type Msg;

    /// Cập nhật trạng thái ứng dụng theo một thông điệp.
    fn update(&mut self, msg: Self::Msg);

    /// Dựng cây mô tả từ trạng thái hiện tại.
    fn view(&self) -> Element<Self::Msg>;

    /// Theme dùng cho layout và vẽ. Được hỏi mỗi lần `view` được dựng lại. Mặc định: [`Theme::light`].
    fn theme(&self) -> Theme {
        Theme::light()
    }

    /// Thông điệp từ widget. Mặc định gọi [`Ui::update`]. Ghi đè để dùng `cx` (hẹn giờ, proxy, thoát).
    fn on_message(&mut self, msg: Self::Msg, cx: &mut UiCx<'_>) {
        let _ = cx;
        self.update(msg);
    }

    /// Phím tắt cấp app: mọi lần NHẤN phím (kể cả lặp) đi qua đây TRƯỚC widget đang focus, kể cả khi widget
    /// đó giữ mọi phím ([`KeyCapture::ALL`](crate::components::KeyCapture::ALL)); đó là lối thoát để
    /// `Ctrl+Shift+P` (bảng lệnh) hay `Ctrl+Shift+T` (tab mới) luôn dùng được trong terminal. Trả
    /// [`EventFlow::Handled`] để chặn phím không tới nơi khác. Thứ tự đầy đủ ở `dispatch`. Mặc định
    /// `Continue`. Dùng [`Shortcuts`](crate::shortcuts::Shortcuts) để so khớp.
    ///
    /// Khung: sau mọi lời gọi, `view` được dựng lại ở khung kế tiếp, trừ khi phím sau đó chỉ làm một `ScrollView` cuộn
    /// (U7: chỉ layout/paint) và `on_key` không tự đánh dấu (`cx.invalidate`, `cx.request_redraw*`). Trả `Handled` thì UI **tự xin một khung**
    /// nên thay đổi trạng thái hiện ra ngay, không cần `cx.request_redraw`. Trả `Continue` thì UI không xin
    /// thêm khung vì `on_key` (phím đi tiếp tới widget hay `on_platform_event`): nếu đã đổi trạng thái mà vẫn
    /// trả `Continue`, app phải tự gọi `cx.request_redraw`.
    fn on_key(&mut self, key: &KeyPress, cx: &mut UiCx<'_>) -> EventFlow {
        let _ = (key, cx);
        EventFlow::Continue
    }

    /// Sự kiện nền tảng mà UI không tự xử lý: `Woken`, `Timer` không phải của UI, `CloseRequested`,
    /// `FocusChanged`, `Frame` và `Resized` (sau khi UI đã lưu kích thước); nút chuột phụ, cuộn mà không
    /// `ScrollView` nào nhận (con lăn trên `ScrollView` còn cuộn được do UI xử lý, không tới đây) và
    /// `ModifiersChanged` (trừ nút giữa trên một tab đóng được và cuộn mà thanh tab dùng: mục "Thanh tab" ở
    /// `dispatch`); cùng phím, `TextInput`, `Ime*` và lần nhả phím do widget **nhận chúng** chuyển tiếp
    /// (chỉ widget "app đóng vai", không phải nút; dùng `UiCx::event_target` để biết đích). Di chuyển con trỏ và
    /// nút chính không còn tới đây: UI xử lý hết. Phần tới một canvas (phím, chữ, IME của canvas đang nhận; nút
    /// phụ và cuộn trên canvas có bộ nhận) đi tới `Canvas::on_event`, không tới đây; phần tới một ô nhập văn bản (`TextInput`:
    /// phím, chữ, IME, lần nhả phím) do ô xử lý, cũng không tới đây. App tự áp cập nhật vào trạng
    /// thái của mình; sau lời gọi này `view` sẽ được dựng lại ở khung kế tiếp, nhưng app phải TỰ hẹn khung
    /// (`cx.request_redraw` hoặc `cx.request_redraw_after` để gộp khung): `Woken` không tự xin khung.
    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        let _ = (event, cx);
        EventFlow::Continue
    }
}

/// Experimental: Kết quả một lần `reconcile` (các danh sách theo thứ tự duyệt trước của cây tương ứng).
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct ReconcileReport {
    /// Widget mới xuất hiện (state mặc định).
    pub added: Vec<WidgetId>,
    /// Widget biến mất; state đã bị dọn.
    pub removed: Vec<WidgetId>,
    /// Widget còn id cũ nhưng đổi loại, hoặc có tổ tiên đổi loại; state đã được đặt lại về mặc định.
    pub reset: Vec<WidgetId>,
    /// Chủ pointer capture bị hủy vì widget bị xóa, đổi loại, có tổ tiên đổi loại, hoặc không có trong cây
    /// mới (kể cả id chưa từng tồn tại).
    pub capture_cancelled: Option<WidgetId>,
    /// Widget đang focus bị bỏ focus vì bị xóa hoặc đặt lại (đổi loại, hoặc tổ tiên đổi loại).
    pub focus_cleared: Option<WidgetId>,
}

#[derive(Debug, Clone)]
struct Entry {
    tag: &'static str,
    state: WidgetState,
    /// Thế hệ của đời widget này: cấp mới mỗi khi widget xuất hiện hoặc bị đặt lại (xem `UiRuntime::life`).
    generation: u64,
}

/// Experimental: Runtime của UI: giữ state widget theo `WidgetId`, pointer capture, widget đang focus, widget đang
/// hover, ngăn xếp modal đang mở cùng đích trả focus của chúng (U-OVERLAY), hai mẩu trạng thái cuộn của U7: yêu cầu
/// cuộn vào tầm nhìn đang chờ (do focus sinh ra hay do app, `UiCx::scroll_into_view`; chỉ bộ phân xử ở
/// `crate::widgets::scroll` đổi nó) và cờ cần layout lại, cùng thế hệ đời widget và trạng thái theo đời canvas
/// (U-CANVAS, `CanvasLife`). KHÔNG có logic layout/vẽ.
///
/// Không generic theo `Msg` (khác tên `UiRuntime<Msg>` trong brief): runtime không lưu `Msg` nào, chỉ
/// `reconcile` nhìn cây `Element<Msg>`, nên gắn tham số kiểu vào struct sẽ buộc thêm một trường
/// `PhantomData` không mang dữ liệu.
#[derive(Debug, Clone, Default)]
pub struct UiRuntime {
    states: std::collections::HashMap<WidgetId, Entry>,
    order: Vec<WidgetId>,
    capture: crate::capture::PointerCapture,
    focus: Option<WidgetId>,
    hover: Option<WidgetId>,
    /// Modal đang mở (U-OVERLAY), theo **thứ tự cây** (thứ tự duyệt trước, không phải thứ tự mở): phần tử cuối là
    /// modal trên cùng. Dựng lại mỗi khung từ cây; chỉ `dispatch::settle_overlays` ghi.
    overlays: Vec<OverlayEntry>,
    /// Thế hệ cấp gần nhất (tăng dần, không bao giờ dùng lại trong một runtime và các bản clone của nó).
    generations: u64,
    /// Mọi trạng thái gắn theo đời canvas (bộ nhớ đệm lệnh vẽ, cỡ, vùng IME, focus/hover/capture đã báo, chuỗi nhấp);
    /// mỗi bản clone có bảng riêng.
    canvas: crate::widgets::canvas::CanvasLife,
    /// Yêu cầu cuộn vào tầm nhìn đang chờ lần chốt khung kế tiếp (do focus hay do app); chỉ bộ phân xử
    /// [`ScrollIntent::arbitrate`] đổi nó (`scroll_intent`).
    scroll_pending: PendingScroll,
    /// Có thay đổi cuộn chưa được layout phản ánh: khung kế tiếp phải layout lại (không dựng lại `view`).
    relayout: bool,
}

/// Một modal đang mở và đích trả focus khi nó đóng. Lưu trong [`UiRuntime`] để sống qua các khung và được hoàn tác
/// cùng runtime khi dựng khung lỗi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OverlayEntry {
    /// Id của nút `modal`.
    pub modal: WidgetId,
    /// Đích trả focus khi modal này đóng: ký ức của **tầng ngay dưới** nó theo thứ tự cây hiện tại (modal ngay dưới,
    /// hoặc nền nếu nó là modal dưới cùng), tức widget giữ focus lần cuối khi tầng đó ở trên cùng. `None`: tầng dưới
    /// chưa có ký ức (chưa từng ở trên cùng, hoặc widget đã rời cây). Giá trị đi theo tầng chứ không theo modal: thay
    /// hay đổi chỗ modal thì `restore` được tính lại (xem `dispatch::settle_overlays`).
    pub restore: Option<WidgetId>,
}

impl UiRuntime {
    /// Experimental: Runtime rỗng.
    pub fn new() -> Self {
        Self::default()
    }

    /// Experimental: Đồng bộ state với cây mới: widget mới có state mặc định, widget còn lại giữ state,
    /// widget đổi loại tại cùng id (và cả cây con của nó) bị đặt lại, widget biến mất bị dọn (và hủy capture của nó).
    /// Widget mới và widget bị đặt lại bắt đầu một **đời** mới (thế hệ mới); đời của widget bị gỡ hoặc bị đặt lại
    /// kết thúc ngay tại đây, cùng mọi trạng thái canvas gắn với nó.
    ///
    /// Lỗi (trùng khóa) được phát hiện TRƯỚC khi đổi gì, nên khi `Err` runtime giữ nguyên.
    pub fn reconcile<Msg>(
        &mut self,
        root: &Element<Msg>,
    ) -> Result<ReconcileReport, ReconcileError> {
        let resolved = resolve_ids(root)?;
        let mut report = ReconcileReport::default();
        let live: HashSet<&WidgetId> = resolved.iter().map(|w| &w.id).collect();
        for id in &self.order {
            if !live.contains(id) {
                self.states.remove(id);
                report.removed.push(id.clone());
            }
        }
        // Duyệt trước: cha được xử lý trước con, nên cha đã bị đặt lại thì con thấy ngay qua `reset_ids`.
        let mut reset_ids: HashSet<WidgetId> = HashSet::new();
        for widget in &resolved {
            let parent_reset = widget
                .id
                .parent()
                .is_some_and(|parent| reset_ids.contains(&parent));
            match self.states.get_mut(&widget.id) {
                Some(entry) if entry.tag == widget.tag && !parent_reset => {}
                Some(entry) => {
                    self.generations += 1;
                    *entry = Entry {
                        tag: widget.tag,
                        state: WidgetState::default(),
                        generation: self.generations,
                    };
                    reset_ids.insert(widget.id.clone());
                    report.reset.push(widget.id.clone());
                }
                None => {
                    self.generations += 1;
                    self.states.insert(
                        widget.id.clone(),
                        Entry {
                            tag: widget.tag,
                            state: WidgetState::default(),
                            generation: self.generations,
                        },
                    );
                    report.added.push(widget.id.clone());
                }
            }
        }
        self.order = resolved.into_iter().map(|w| w.id).collect();
        let mut gone: Vec<WidgetId> = report
            .removed
            .iter()
            .chain(&report.reset)
            .cloned()
            .collect();
        // Chủ capture không có trong cây mới (kể cả id chưa từng tồn tại) cũng bị hủy.
        if let Some(owner) = self.capture.owner()
            && !self.states.contains_key(owner)
        {
            gone.push(owner.clone());
        }
        // Đời của mọi id bị gỡ hoặc đặt lại (kể cả vì tổ tiên đổi loại, khi chính nó giữ id và loại) kết thúc: một
        // lời gọi cho mọi trạng thái canvas (lệnh vẽ, cỡ, IME, đã báo, chuỗi nhấp; `CanvasLife::retire`).
        self.canvas.retire(&gone);
        report.capture_cancelled = self.capture.widgets_removed(&gone);
        if self.hover.as_ref().is_some_and(|h| gone.contains(h)) {
            self.hover = None;
        }
        if self.focus.as_ref().is_some_and(|f| gone.contains(f)) {
            report.focus_cleared = self.focus.take();
        }
        Ok(report)
    }

    /// Experimental: Số widget đang có state.
    pub fn len(&self) -> usize {
        self.states.len()
    }

    /// Experimental: Chưa có widget nào.
    pub fn is_empty(&self) -> bool {
        self.states.is_empty()
    }

    /// Experimental: Widget có đang được runtime theo dõi không.
    pub fn contains(&self, id: &WidgetId) -> bool {
        self.states.contains_key(id)
    }

    /// Experimental: State của widget.
    pub fn state(&self, id: &WidgetId) -> Option<&WidgetState> {
        self.states.get(id).map(|e| &e.state)
    }

    /// Experimental: State có thể sửa của widget.
    pub fn state_mut(&mut self, id: &WidgetId) -> Option<&mut WidgetState> {
        self.states.get_mut(id).map(|e| &mut e.state)
    }

    /// Experimental: Trạng thái pointer capture.
    pub fn capture(&self) -> &crate::capture::PointerCapture {
        &self.capture
    }

    /// Experimental: Pointer capture có thể sửa (nơi gọi `begin`/`release`/hủy theo sự kiện).
    pub fn capture_mut(&mut self) -> &mut crate::capture::PointerCapture {
        &mut self.capture
    }

    /// Đời hiện tại của widget `id` (id và thế hệ), nếu runtime đang theo dõi nó.
    pub(crate) fn life(&self, id: &WidgetId) -> Option<crate::widgets::canvas::Life> {
        self.generation(id)
            .map(|generation| crate::widgets::canvas::Life {
                id: id.clone(),
                generation,
            })
    }

    /// Thế hệ của đời hiện tại của widget `id`: cấp mới mỗi khi `reconcile` thấy nó xuất hiện hoặc đặt lại nó.
    pub(crate) fn generation(&self, id: &WidgetId) -> Option<u64> {
        self.states.get(id).map(|entry| entry.generation)
    }

    /// Trạng thái theo đời canvas (`paint` ghi bộ nhớ đệm qua `&UiRuntime`).
    pub(crate) fn canvas_life(&self) -> &crate::widgets::canvas::CanvasLife {
        &self.canvas
    }

    /// Trạng thái theo đời canvas, có thể sửa (`dispatch`: đã báo, chuỗi nhấp).
    pub(crate) fn canvas_life_mut(&mut self) -> &mut crate::widgets::canvas::CanvasLife {
        &mut self.canvas
    }

    /// Experimental: Widget đang giữ focus bàn phím, nếu có. Bị bỏ (về `None`) khi widget bị xóa khỏi cây
    /// hoặc đặt lại ở lần `reconcile` kế tiếp.
    pub fn focused(&self) -> Option<&WidgetId> {
        self.focus.as_ref()
    }

    /// Experimental: Widget bấm được mà con trỏ đang ở trên (vô hiệu thì không tính), nếu có.
    pub fn hovered(&self) -> Option<&WidgetId> {
        self.hover.as_ref()
    }

    /// Ngăn xếp modal đang mở (xem [`OverlayEntry`]).
    pub(crate) fn overlays_mut(&mut self) -> &mut Vec<OverlayEntry> {
        &mut self.overlays
    }

    /// Đặt widget focus (cập nhật `WidgetState::focused`); `true` nếu có đổi. Id không có trong runtime bị
    /// coi như `None`.
    ///
    /// Setter **duy nhất** của focus, nên cũng là chỗ duy nhất huỷ preedit của ô nhập văn bản vừa mất focus (U8b r4):
    /// huỷ **ngay lúc** focus rời ô, không đợi cuối lô thông điệp, nên rời ô rồi quay lại cùng ô trong một lô (hai
    /// `on_message` gọi `UiCx::blur` rồi `UiCx::focus`) vẫn huỷ preedit.
    pub(crate) fn set_focus(&mut self, id: Option<WidgetId>) -> bool {
        let id = id.filter(|i| self.states.contains_key(i));
        if self.focus == id {
            return false;
        }
        if let Some(old) = self.focus.take()
            && let Some(entry) = self.states.get_mut(&old)
        {
            entry.state.focused = false;
            let composing = entry
                .state
                .edit
                .as_ref()
                .and_then(|e| e.preedit())
                .is_some();
            if composing && let Some(mut edit) = entry.state.edit.clone() {
                edit.apply(crate::text_edit::EditCommand::ClearPreedit);
                self.set_edit(&old, Some(edit));
            }
        }
        if let Some(new) = &id
            && let Some(entry) = self.states.get_mut(new)
        {
            entry.state.focused = true;
        }
        self.focus = id;
        true
    }

    /// Experimental: Độ lệch cuộn (dp) mà runtime đang giữ cho widget `id`, `None` nếu widget không có trong
    /// runtime. Với `ScrollView` đó là giá trị `layout` sẽ áp ở khung kế tiếp (sau khi kẹp vào
    /// `[0, max_offset]`); sau mỗi khung dựng xong, giá trị đã nằm trong khoảng đó. Độ lệch **đã áp** (kẹp và
    /// snap vào pixel vật lý) của khung đã dựng nằm ở
    /// [`LayoutNode::scroll`](crate::layouts::LayoutNode::scroll).
    pub fn scroll_offset(&self, id: &WidgetId) -> Option<f32> {
        self.states.get(id).map(|e| e.state.scroll_offset)
    }

    /// Đặt độ lệch cuộn (`WidgetState::scroll_offset`) của `id`: setter duy nhất của nó (H5), cho cả `ScrollView`
    /// (U7) lẫn dải tab của `TabBar` (U-TABS); `true` nếu có đổi. Có đổi thì khung kế tiếp phải layout lại
    /// (`needs_relayout`; với `TabBar` là siêu tập an toàn, như hàng `LAYOUT | PAINT` của `invalidation`). Id không có
    /// trong runtime: không làm gì.
    pub(crate) fn set_scroll_offset(&mut self, id: &WidgetId, offset: f32) -> bool {
        let Some(entry) = self.states.get_mut(id) else {
            return false;
        };
        // So từng bit: `NaN` thay `NaN` (cùng bit) không phải đổi, `0.0` thay `-0.0` là đổi. NaN ghi vào một `ScrollView`
        // vẫn đặt cờ layout lại, và lần layout đó kẹp nó về 0 (`scroll::sync_offsets`).
        if entry.state.scroll_offset.to_bits() == offset.to_bits() {
            return false;
        }
        entry.state.scroll_offset = offset;
        self.relayout = true;
        true
    }

    /// Báo một nguồn thay đổi cuộn cho bộ phân xử ([`ScrollIntent::arbitrate`], bảng ở `crate::widgets::scroll`): mọi
    /// nguồn (con lăn, phím, nhấn/kéo thanh cuộn, focus đổi, `blur`, `scroll_into_view`) gọi hàm này **trước** khi đổi độ
    /// lệch. Còn yêu cầu đang chờ thì khung kế tiếp phải layout lại để thực hiện nó.
    pub(crate) fn scroll_intent(&mut self, intent: ScrollIntent) {
        self.scroll_pending = intent.arbitrate(std::mem::take(&mut self.scroll_pending));
        if self.scroll_pending.is_some() {
            self.relayout = true;
        }
    }

    /// Lấy (và xoá) yêu cầu cuộn đang chờ lúc chốt khung: đích cần cuộn tới, hoặc `None` nếu không có hay yêu cầu do
    /// focus mà đích không còn giữ focus ([`PendingScroll::take_for_frame`]).
    pub(crate) fn take_scroll_request(&mut self) -> Option<WidgetId> {
        self.scroll_pending.take_for_frame(self.focus.as_ref())
    }

    /// Có đổi cuộn chưa được layout phản ánh không.
    pub(crate) fn needs_relayout(&self) -> bool {
        self.relayout
    }

    /// Layout vừa được tính theo state hiện tại.
    pub(crate) fn clear_relayout(&mut self) {
        self.relayout = false;
    }

    /// Đặt widget hover (cập nhật `WidgetState::hovered`); `true` nếu có đổi.
    pub(crate) fn set_hover(&mut self, id: Option<WidgetId>) -> bool {
        let id = id.filter(|i| self.states.contains_key(i));
        if self.hover == id {
            return false;
        }
        if let Some(old) = self.hover.take()
            && let Some(entry) = self.states.get_mut(&old)
        {
            entry.state.hovered = false;
            entry.state.hover_part = None;
        }
        if let Some(new) = &id
            && let Some(entry) = self.states.get_mut(new)
        {
            entry.state.hovered = true;
        }
        self.hover = id;
        true
    }

    /// Đặt state soạn thảo (`WidgetState::edit`) của `id`: setter duy nhất của nó (H5); `true` nếu có đổi. Chỉ đổi vẽ
    /// (hàng `PAINT` của `invalidation`), không xin layout lại. Id không có trong runtime: không làm gì.
    pub(crate) fn set_edit(
        &mut self,
        id: &WidgetId,
        edit: Option<crate::text_edit::TextEditState>,
    ) -> bool {
        match self.states.get_mut(id) {
            Some(entry) if entry.state.edit != edit => {
                entry.state.edit = edit;
                true
            }
            _ => false,
        }
    }

    /// Đặt độ lệch cuộn ngang của chữ (`WidgetState::text_scroll_x`) của `id`: setter duy nhất của nó (H5); `true` nếu có
    /// đổi (so từng bit, như `set_scroll_offset`). Chỉ đổi vẽ, không xin layout lại.
    pub(crate) fn set_text_scroll_x(&mut self, id: &WidgetId, x: f32) -> bool {
        match self.states.get_mut(id) {
            Some(entry) if entry.state.text_scroll_x.to_bits() != x.to_bits() => {
                entry.state.text_scroll_x = x;
                true
            }
            _ => false,
        }
    }

    /// Đặt hàng hoạt động (`WidgetState::active_item`) của danh sách `id`; `true` nếu có đổi (cho bit `PAINT`: vòng focus
    /// của hàng). Không cần layout lại: hình học không phụ thuộc nó. Chỉ có hiệu lực với widget có trong runtime.
    pub(crate) fn set_active_item(&mut self, id: &WidgetId, active: Option<Key>) -> bool {
        match self.states.get_mut(id) {
            Some(entry) if entry.state.active_item != active => {
                entry.state.active_item = active;
                true
            }
            _ => false,
        }
    }

    /// Đặt vùng con đang được trỏ (`WidgetState::hover_part`) của widget **đang hover**; `true` nếu có đổi.
    /// Không có widget hover thì không làm gì (`set_hover` đã xoá vùng con của widget cũ).
    pub(crate) fn set_hover_part(&mut self, part: Option<usize>) -> bool {
        let Some(id) = &self.hover else {
            return false;
        };
        match self.states.get_mut(id) {
            Some(entry) if entry.state.hover_part != part => {
                entry.state.hover_part = part;
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::components::Element;
    use crate::id::{Key, WidgetId};

    type El = Element<()>;

    fn ids(root: &El) -> Vec<String> {
        resolve_ids(root)
            .expect("không trùng khóa")
            .iter()
            .map(|w| w.id.to_string())
            .collect()
    }

    #[test]
    fn lone_root_gets_root_id() {
        let w = resolve_ids(&El::label("x")).unwrap();
        assert_eq!(w.len(), 1);
        assert_eq!(w[0].id, WidgetId::root());
        assert_eq!(w[0].tag, "label");
    }

    #[test]
    fn root_key_does_not_change_root_id() {
        let w = resolve_ids(&El::label("x").with_key("k")).unwrap();
        assert!(w[0].id.is_root());
    }

    #[test]
    fn unkeyed_children_are_identified_by_position_in_preorder() {
        let tree = El::column(vec![
            El::label("a"),
            El::row(vec![El::label("b")]),
            El::label("c"),
        ]);
        assert_eq!(ids(&tree), ["/", "/#0", "/#1", "/#1/#0", "/#2"]);
    }

    #[test]
    fn keyed_children_are_identified_by_key() {
        let tree = El::column(vec![
            El::label("a").with_key("a"),
            El::label("b").with_key("b"),
        ]);
        assert_eq!(ids(&tree), ["/", "/@a", "/@b"]);
    }

    #[test]
    fn position_counts_only_unkeyed_siblings() {
        let tree = El::column(vec![
            El::label("k").with_key("k"),
            El::label("u0"),
            El::label("m").with_key("m"),
            El::label("u1"),
        ]);
        assert_eq!(ids(&tree), ["/", "/@k", "/#0", "/@m", "/#1"]);
    }

    #[test]
    fn reordering_keyed_siblings_keeps_the_same_ids() {
        let a = El::column(vec![
            El::label("1").with_key("one"),
            El::label("2").with_key("two"),
        ]);
        let b = El::column(vec![
            El::label("2").with_key("two"),
            El::label("1").with_key("one"),
        ]);
        let mut ia = ids(&a);
        let mut ib = ids(&b);
        assert_ne!(ia, ib, "thứ tự duyệt khác nhau");
        ia.sort();
        ib.sort();
        assert_eq!(ia, ib);
    }

    #[test]
    fn duplicate_key_in_same_parent_is_a_typed_error() {
        let tree = El::column(vec![
            El::label("a").with_key("dup"),
            El::label("b"),
            El::label("c").with_key("dup"),
        ]);
        let err = resolve_ids(&tree).unwrap_err();
        assert_eq!(
            err,
            ReconcileError::DuplicateKey {
                parent: WidgetId::root(),
                key: Key::new("dup"),
            }
        );
        assert!(err.to_string().contains("dup"));
    }

    #[test]
    fn duplicate_key_is_reported_with_its_nested_parent() {
        let tree = El::column(vec![
            El::row(vec![
                El::label("a").with_key("d"),
                El::label("b").with_key("d"),
            ])
            .with_key("r"),
        ]);
        match resolve_ids(&tree).unwrap_err() {
            ReconcileError::DuplicateKey { parent, key } => {
                assert_eq!(parent.to_string(), "/@r");
                assert_eq!(key, Key::new("d"));
            }
        }
    }

    #[test]
    fn same_key_under_different_parents_is_fine() {
        let tree = El::column(vec![
            El::row(vec![El::label("a").with_key("x")]).with_key("p"),
            El::row(vec![El::label("b").with_key("x")]).with_key("q"),
        ]);
        assert_eq!(ids(&tree), ["/", "/@p", "/@p/@x", "/@q", "/@q/@x"]);
    }
}

#[cfg(test)]
mod runtime_tests {
    use super::*;
    use crate::components::Element;
    use crate::id::{Key, WidgetId};

    type El = Element<()>;

    fn kid(k: &str) -> WidgetId {
        WidgetId::root().keyed_child(Key::new(k))
    }

    fn pos(n: usize) -> WidgetId {
        WidgetId::root().positional_child(n)
    }

    fn scroll_of(rt: &UiRuntime, id: &WidgetId) -> f32 {
        rt.state(id).expect("có state").scroll_offset
    }

    fn set_scroll(rt: &mut UiRuntime, id: &WidgetId, v: f32) {
        rt.state_mut(id).expect("có state").scroll_offset = v;
    }

    fn keyed_list(keys: &[&str]) -> El {
        El::column(
            keys.iter()
                .map(|k| El::scroll_view(vec![]).with_key(*k))
                .collect(),
        )
    }

    #[test]
    fn new_runtime_is_empty() {
        let rt = UiRuntime::new();
        assert_eq!(rt.len(), 0);
        assert!(rt.is_empty());
        assert_eq!(rt.capture().owner(), None);
    }

    #[test]
    fn first_reconcile_adds_every_widget_with_default_state() {
        let mut rt = UiRuntime::new();
        let report = rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        assert_eq!(report.added, [WidgetId::root(), kid("a"), kid("b")]);
        assert!(report.removed.is_empty() && report.reset.is_empty());
        assert_eq!(rt.len(), 3);
        assert_eq!(rt.state(&kid("a")), Some(&WidgetState::default()));
    }

    #[test]
    fn reconciling_same_tree_again_changes_nothing() {
        let mut rt = UiRuntime::new();
        let tree = keyed_list(&["a"]);
        rt.reconcile(&tree).unwrap();
        set_scroll(&mut rt, &kid("a"), 7.0);
        let report = rt.reconcile(&tree).unwrap();
        assert_eq!(report, ReconcileReport::default());
        assert_eq!(scroll_of(&rt, &kid("a")), 7.0);
    }

    #[test]
    fn keyed_widget_keeps_state_when_reordered_in_same_parent() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b", "c"])).unwrap();
        set_scroll(&mut rt, &kid("a"), 1.0);
        set_scroll(&mut rt, &kid("b"), 2.0);
        set_scroll(&mut rt, &kid("c"), 3.0);
        let report = rt.reconcile(&keyed_list(&["c", "a", "b"])).unwrap();
        assert_eq!(report, ReconcileReport::default());
        assert_eq!(scroll_of(&rt, &kid("a")), 1.0);
        assert_eq!(scroll_of(&rt, &kid("b")), 2.0);
        assert_eq!(scroll_of(&rt, &kid("c")), 3.0);
    }

    #[test]
    fn unkeyed_widget_state_stays_with_the_position() {
        let mut rt = UiRuntime::new();
        let two = |a: &str, b: &str| El::column(vec![El::label(a), El::label(b)]);
        rt.reconcile(&two("x", "y")).unwrap();
        set_scroll(&mut rt, &pos(0), 9.0);
        rt.reconcile(&two("y", "x")).unwrap();
        assert_eq!(
            scroll_of(&rt, &pos(0)),
            9.0,
            "state theo vị trí, không theo nội dung"
        );
        assert_eq!(scroll_of(&rt, &pos(1)), 0.0);
    }

    #[test]
    fn inserting_before_an_unkeyed_sibling_shifts_its_state_by_position() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&El::column(vec![El::label("a")])).unwrap();
        set_scroll(&mut rt, &pos(0), 4.0);
        let report = rt
            .reconcile(&El::column(vec![El::label("new"), El::label("a")]))
            .unwrap();
        assert_eq!(report.added, [pos(1)]);
        assert_eq!(scroll_of(&rt, &pos(0)), 4.0);
        assert_eq!(scroll_of(&rt, &pos(1)), 0.0);
    }

    #[test]
    fn vanished_widget_state_is_cleaned_at_next_reconcile() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        set_scroll(&mut rt, &kid("b"), 5.0);
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.removed, [kid("b")]);
        assert!(!rt.contains(&kid("b")));
        assert_eq!(rt.state(&kid("b")), None);
        assert_eq!(rt.len(), 2);
    }

    #[test]
    fn removing_a_subtree_removes_all_descendant_state() {
        let mut rt = UiRuntime::new();
        let with = El::column(vec![
            El::panel(vec![El::label("l"), El::row(vec![El::label("m")])]).with_key("p"),
        ]);
        rt.reconcile(&with).unwrap();
        assert_eq!(rt.len(), 5);
        let report = rt.reconcile(&El::column(vec![])).unwrap();
        assert_eq!(report.removed.len(), 4);
        assert_eq!(rt.len(), 1);
    }

    #[test]
    fn widget_that_returns_after_removal_starts_with_fresh_state() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a"])).unwrap();
        set_scroll(&mut rt, &kid("a"), 8.0);
        rt.reconcile(&keyed_list(&[])).unwrap();
        rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(scroll_of(&rt, &kid("a")), 0.0);
    }

    #[test]
    fn kind_change_at_same_id_resets_state() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&El::column(vec![El::scroll_view(vec![]).with_key("w")]))
            .unwrap();
        set_scroll(&mut rt, &kid("w"), 6.0);
        let report = rt
            .reconcile(&El::column(vec![El::panel(vec![]).with_key("w")]))
            .unwrap();
        assert_eq!(report.reset, [kid("w")]);
        assert!(report.added.is_empty() && report.removed.is_empty());
        assert_eq!(scroll_of(&rt, &kid("w")), 0.0);
    }

    #[test]
    fn duplicate_key_is_an_error_and_leaves_runtime_untouched() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        set_scroll(&mut rt, &kid("a"), 3.0);
        rt.capture_mut().begin(kid("b")).unwrap();
        let err = rt.reconcile(&keyed_list(&["a", "a"])).unwrap_err();
        assert!(matches!(err, ReconcileError::DuplicateKey { .. }));
        assert_eq!(rt.len(), 3);
        assert!(rt.contains(&kid("b")), "state cũ không bị dọn khi lỗi");
        assert_eq!(scroll_of(&rt, &kid("a")), 3.0);
        assert_eq!(rt.capture().owner(), Some(&kid("b")));
    }

    #[test]
    fn capture_is_cancelled_when_its_widget_is_removed() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        rt.capture_mut().begin(kid("b")).unwrap();
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.capture_cancelled, Some(kid("b")));
        assert_eq!(rt.capture().owner(), None);
    }

    #[test]
    fn capture_on_an_id_that_never_existed_is_cancelled_by_next_reconcile() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a"])).unwrap();
        rt.capture_mut().begin(kid("ghost")).unwrap();
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.capture_cancelled, Some(kid("ghost")));
        assert_eq!(rt.capture().owner(), None);
    }

    #[test]
    fn parent_kind_change_resets_whole_subtree() {
        let tree = |outer: fn(Vec<El>) -> El| {
            outer(vec![
                El::column(vec![El::scroll_view(vec![]).with_key("deep")]).with_key("mid"),
            ])
            .with_key("top")
        };
        let mut rt = UiRuntime::new();
        let root = |inner: El| El::column(vec![inner]);
        rt.reconcile(&root(tree(El::panel))).unwrap();
        let deep = WidgetId::root()
            .keyed_child(Key::new("top"))
            .keyed_child(Key::new("mid"))
            .keyed_child(Key::new("deep"));
        set_scroll(&mut rt, &deep, 9.0);
        rt.capture_mut().begin(deep.clone()).unwrap();
        let report = rt.reconcile(&root(tree(El::column))).unwrap();
        assert_eq!(
            report.reset.len(),
            3,
            "cha đổi loại kéo theo cả hai con: {report:?}"
        );
        assert!(report.reset.contains(&deep));
        assert_eq!(scroll_of(&rt, &deep), 0.0, "state con bị đặt lại");
        assert_eq!(report.capture_cancelled, Some(deep));
    }

    #[test]
    fn unchanged_parent_keeps_children_state() {
        let mut rt = UiRuntime::new();
        let t = || {
            El::column(vec![
                El::panel(vec![El::scroll_view(vec![]).with_key("w")]).with_key("p"),
            ])
        };
        rt.reconcile(&t()).unwrap();
        let w = WidgetId::root()
            .keyed_child(Key::new("p"))
            .keyed_child(Key::new("w"));
        set_scroll(&mut rt, &w, 4.0);
        let report = rt.reconcile(&t()).unwrap();
        assert!(report.reset.is_empty());
        assert_eq!(scroll_of(&rt, &w), 4.0);
    }

    #[test]
    fn capture_is_kept_when_other_widgets_are_removed() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        rt.capture_mut().begin(kid("a")).unwrap();
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.capture_cancelled, None);
        assert_eq!(rt.capture().owner(), Some(&kid("a")));
    }

    #[test]
    fn capture_is_cancelled_when_its_widget_changes_kind() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&El::column(vec![El::scroll_view(vec![]).with_key("w")]))
            .unwrap();
        rt.capture_mut().begin(kid("w")).unwrap();
        let report = rt
            .reconcile(&El::column(vec![El::panel(vec![]).with_key("w")]))
            .unwrap();
        assert_eq!(report.capture_cancelled, Some(kid("w")));
    }

    #[test]
    fn focus_is_cleared_when_the_focused_widget_is_removed_or_reset() {
        let mut rt = UiRuntime::new();
        rt.reconcile(&keyed_list(&["a", "b"])).unwrap();
        assert!(rt.set_focus(Some(kid("b"))));
        assert!(!rt.set_focus(Some(kid("b"))), "không đổi");
        assert_eq!(rt.focused(), Some(&kid("b")));
        assert!(rt.state(&kid("b")).unwrap().focused);
        assert!(!rt.state(&kid("a")).unwrap().focused);
        let report = rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(report.focus_cleared, Some(kid("b")));
        assert_eq!(rt.focused(), None);

        rt.reconcile(&El::column(vec![El::scroll_view(vec![]).with_key("w")]))
            .unwrap();
        rt.set_focus(Some(kid("w")));
        let report = rt
            .reconcile(&El::column(vec![El::panel(vec![]).with_key("w")]))
            .unwrap();
        assert_eq!(
            report.focus_cleared,
            Some(kid("w")),
            "đổi loại cũng bỏ focus"
        );
        assert!(!rt.state(&kid("w")).unwrap().focused);
    }

    #[test]
    fn focus_and_hover_survive_an_unrelated_reconcile_and_ignore_unknown_ids() {
        let mut rt = UiRuntime::new();
        let tree = keyed_list(&["a", "b"]);
        rt.reconcile(&tree).unwrap();
        rt.set_focus(Some(kid("a")));
        rt.set_hover(Some(kid("b")));
        assert_eq!(rt.hovered(), Some(&kid("b")));
        assert!(rt.state(&kid("b")).unwrap().hovered);
        let report = rt.reconcile(&tree).unwrap();
        assert_eq!(report.focus_cleared, None);
        assert_eq!(rt.focused(), Some(&kid("a")));
        assert_eq!(rt.hovered(), Some(&kid("b")));
        assert!(rt.set_focus(Some(kid("ghost"))), "a mất focus");
        assert_eq!(rt.focused(), None, "id lạ coi như bỏ focus");
        assert!(!rt.state(&kid("a")).unwrap().focused);
        rt.reconcile(&keyed_list(&["a"])).unwrap();
        assert_eq!(rt.hovered(), None, "hover của widget bị xóa cũng bị bỏ");
    }

    #[test]
    fn state_count_does_not_grow_with_churn() {
        let mut rt = UiRuntime::new();
        for round in 0..200 {
            let keys: Vec<String> = (round..round + 5).map(|i| format!("k{i}")).collect();
            let refs: Vec<&str> = keys.iter().map(String::as_str).collect();
            rt.reconcile(&keyed_list(&refs)).unwrap();
            assert_eq!(rt.len(), 6, "vòng {round}: root + 5 con, không rò state");
        }
    }
}

#[cfg(test)]
mod ui_tests {
    use super::*;
    use crate::components::{Element, ElementKind};

    #[derive(Debug, Clone, PartialEq)]
    enum Msg {
        Inc,
        Reset,
    }

    struct Counter {
        n: u32,
    }

    impl Ui for Counter {
        type Msg = Msg;

        fn update(&mut self, msg: Msg) {
            match msg {
                Msg::Inc => self.n += 1,
                Msg::Reset => self.n = 0,
            }
        }

        fn view(&self) -> Element<Msg> {
            let mut children = vec![
                Element::label(format!("n = {}", self.n)),
                Element::button("+", Msg::Inc).with_key("inc"),
            ];
            if self.n > 0 {
                children.push(Element::button("reset", Msg::Reset).with_key("reset"));
            }
            Element::column(children)
        }
    }

    fn press(tree: &Element<Msg>, key: &str) -> Option<Msg> {
        tree.children()
            .iter()
            .find(|c| c.key().is_some_and(|k| k.as_str() == key))
            .and_then(|c| match c.kind() {
                ElementKind::Button { on_press, .. } => on_press.clone(),
                _ => None,
            })
    }

    #[test]
    fn view_is_a_pure_function_of_model() {
        let c = Counter { n: 2 };
        assert_eq!(c.view(), c.view());
    }

    #[test]
    fn message_round_trip_updates_model_and_view() {
        let mut app = Counter { n: 0 };
        let mut rt = UiRuntime::new();
        rt.reconcile(&app.view()).unwrap();
        assert_eq!(rt.len(), 3);

        let msg = press(&app.view(), "inc").expect("nút + có thông điệp");
        app.update(msg);
        assert_eq!(app.n, 1);

        let report = rt.reconcile(&app.view()).unwrap();
        assert_eq!(report.added.len(), 1, "nút reset xuất hiện");
        assert_eq!(rt.len(), 4);

        app.update(press(&app.view(), "reset").unwrap());
        assert_eq!(app.n, 0);
        let report = rt.reconcile(&app.view()).unwrap();
        assert_eq!(report.removed.len(), 1, "nút reset biến mất, state bị dọn");
        assert_eq!(rt.len(), 3);
    }

    #[test]
    fn widget_state_survives_model_updates() {
        let mut app = Counter { n: 0 };
        let mut rt = UiRuntime::new();
        rt.reconcile(&app.view()).unwrap();
        let inc = WidgetId::root().keyed_child("inc".into());
        rt.state_mut(&inc).unwrap().hovered = true;
        app.update(Msg::Inc);
        rt.reconcile(&app.view()).unwrap();
        assert!(rt.state(&inc).unwrap().hovered);
    }

    /// Giới hạn đã ghi trong tài liệu: cây vài trăm tầng vẫn phân giải đúng (không panic, không tràn).
    #[test]
    fn a_few_hundred_levels_deep_tree_resolves() {
        let depth = 300;
        let mut tree = Element::<()>::label("leaf");
        for _ in 0..depth {
            tree = Element::<()>::column(vec![tree]);
        }
        let resolved = resolve_ids(&tree).expect("không có key trùng");
        assert_eq!(resolved.len(), depth + 1);
        let mut rt = UiRuntime::default();
        rt.reconcile(&tree).expect("reconcile cây sâu");
        assert_eq!(rt.len(), depth + 1);
    }
}
