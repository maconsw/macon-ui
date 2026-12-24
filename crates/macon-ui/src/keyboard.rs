//! Máy trạng thái bàn phím của lớp UI: phím đang giữ đi đâu, `TextInput` kế tiếp thuộc lần nhấn nào, và yêu
//! cầu focus đang chờ.
//!
//! Mô-đun riêng tư của crate. [`Keyboard`] là chủ **duy nhất** của ba trạng thái dưới đây (nằm trong
//! `InputState` của `dispatch`); `dispatch`, `UiApp` và `UiCx` chỉ đổi chúng qua các hàm chuyển của
//! [`Keyboard`] và [`PendingFocus`], không ai tự đọc focus hiện tại để đoán đích của một phím đang giữ.
//!
//! [`FocusIndex`] (thứ tự focus của một khung) cũng khai báo ở đây; `dispatch` dựng nó cùng chỉ mục input.
//!
//! # Trạng thái
//!
//! - **Bảng đường phím**: với mỗi phím đang giữ (khóa: [`HeldKey`], là **phím vật lý** của sự kiện), một mục
//!   gồm **đích** ([`KeyDest`]) và **thế hệ** (số thứ tự của lần nhấn đã ghi mục). MỌI lần nhấn
//!   không phải lặp ghi một mục, kể cả khi bị nút nuốt, bị `Ui::on_key` dùng, bị điều hướng dùng hay không ai
//!   nhận: lần lặp và lần nhả của phím luôn tra bảng, không bao giờ tra focus lúc chúng tới.
//!
//! # Ghép nhấn/lặp/nhả
//!
//! Theo `PlatformEvent::Key::physical` (vị trí phím, không đổi theo Shift, bố cục hay IME), KHÔNG theo phím
//! logic: nhấn `Shift+1` ra `"!"`, thả Shift trước rồi lặp hay nhả `1` ra `"1"`, cả ba cùng `Digit1` nên lần
//! lặp và lần nhả tới đúng đích của lần nhấn. Phím vật lý không phân biệt được là `Unidentified(0)` (hệ điều
//! hành không báo mã, mã gốc bằng 0, hay sự kiện tổng hợp có ký tự ngoài bố cục US): mọi phím như vậy trùng
//! nhau, nên với riêng giá trị này khóa so **thêm** phím logic chuẩn hoá chữ thường ([`normalized`]) của lần
//! nhấn, như ví dụ `HeldKeys` của engine. `Unidentified(mã ≠ 0)` và `Unnamed(thứ tự)` phân biệt phím bằng chính
//! giá trị đó.
//! - **Ô văn bản**: đích của `TextInput` kế tiếp nếu nó là chữ của lần nhấn (hoặc lần lặp) vừa rồi, cùng thế
//!   hệ của lần nhấn đó. Rỗng thì `TextInput` là văn bản độc lập (IME chốt chữ, dán) và theo focus lúc tới.
//! - **Focus đang chờ** ([`PendingFocus`]): `UiCx::focus` cho widget **chưa có** trong cây hiện tại (widget
//!   có trong cây mà không focus được thì bị từ chối ngay, không thành yêu cầu chờ).
//!
//! # Quy tắc văn bản
//!
//! Engine phát `Key` nhấn rồi **ngay sau đó**, trong cùng một lần gọi của hệ điều hành, `TextInput` nếu phím
//! cho ra chữ (`platform/mod.rs`; không có sự kiện nào chen giữa trên engine thật). Vì vậy:
//! 1. Chỉ lần nhấn (hoặc lặp) của phím **có thể sinh chữ** ([`may_produce_text`]: phím ký tự, Space, phím chưa
//!    nhận diện; không kèm Ctrl-không-Alt hay Logo, giống bộ lọc `key_text` của engine) mới nạp ô văn bản.
//!    Phím không sinh chữ (Tab, Enter, mũi tên, F5, `Ctrl+K`...) làm ô **rỗng**, không để lại gì.
//! 2. Một lần nhấn tiêu thụ **tối đa một** chuỗi chữ: `TextInput` lấy ô ra.
//! 3. Ô **hết hạn** ở mọi sự kiện khác `TextInput` và `RedrawRequested` (con trỏ, phím, `Ime*`, cuộn, phím bổ
//!    trợ, hẹn giờ, focus cửa sổ...). `RedrawRequested` không làm hết hạn vì `Harness` (và host khác) có thể vẽ
//!    một khung giữa hai sự kiện; khung đó xoá widget đích thì ô chuyển sang "không ai nhận".
//!
//! # Thứ tự sự kiện IME
//!
//! Engine (rev đang ghim `ca8b31a`, winit 0.30) **bảo đảm**: `Key` nhấn rồi ngay sau đó `TextInput` lấy từ
//! `KeyEvent.text` của cùng phím. Engine **không bảo đảm** thứ tự giữa `Ime::Commit` (cũng tới dưới dạng
//! `TextInput`, **không gắn nguồn**: `TextInput` từ phím và từ IME là cùng một biến thể) và `Key` của phím làm
//! IME chốt chữ: trên Windows thứ tự đó do `TranslateMessage` và IME quyết định, và chính engine ghi là chưa kiểm
//! (`TextDedup`). Phím mà IME xử lý tới dưới dạng `Key::Unidentified` không chữ
//! (winit: `VK_PROCESSKEY` → `NamedKey::Process`, tên mà engine không có nên đổi thành `Unidentified`). Lớp UI
//! quy định:
//! - commit tới **trước** `Key` của phím chốt, sau một sự kiện khác, hay sau một phím có tên không sinh chữ
//!   (Enter, Tab...): văn bản độc lập, tới widget đang focus lúc nó tới;
//! - commit tới **ngay sau** một lần nhấn có thể sinh chữ mà không ra chữ (gồm `Unidentified` của IME): coi là
//!   chữ của lần nhấn đó, đi theo đích của lần nhấn: tới widget "app đóng vai" đã nhận lần nhấn kể cả khi app vừa
//!   đổi focus lúc nhận nó; bị bỏ nếu lần nhấn bị nuốt (`on_key` trả `Handled`, nút, không ai nhận).
//!
//! Khi app không đổi focus giữa chừng, hai thứ tự cho cùng đích (widget đang focus đã nhận lần nhấn). Hệ quả đã
//! biết của việc không có nguồn: commit IME tới ngay sau một lần nhấn có thể sinh chữ mà lần nhấn đó bị **nuốt**
//! (nút đang focus, `on_key` trả `Handled`, không ai nhận) thì commit bị bỏ cùng lần nhấn, dù nó là văn bản độc
//! lập. Phân biệt chắc chắn chữ của phím với chữ IME cần engine gắn nguồn cho `TextInput` (việc engine
//! `E-TEXTSRC` trong `changes/U6.md`); thứ tự thật trên Windows chưa kiểm trên máy thật.
//!
//! # Bảng chuyển
//!
//! | Sự kiện | Bảng đường phím | Ô văn bản | Focus đang chờ |
//! |---|---|---|---|
//! | nhấn `k` (không lặp), xử lý xong với đích `d` ([`Keyboard::pressed`]) | `khóa(k) → (d, thế hệ mới)`, ghi đè mục cũ cùng khóa (lần nhả trước bị mất) | `(d, thế hệ)` nếu `k` có thể sinh chữ, không thì rỗng | Tab, Shift+Tab, hợp phím thoát: huỷ |
//! | lặp `k` ([`Keyboard::route_of`] rồi [`Keyboard::repeated`]) | không đổi; đích của lần lặp là đích của mục cùng khóa (không có mục: [`KeyDest::Nobody`]), trừ khi `on_key` dùng lần lặp ([`KeyDest::App`]) | đích của lần lặp nếu `k` có thể sinh chữ, không thì rỗng | mục là [`KeyDest::Navigation`]: điều hướng lại, huỷ |
//! | [`Keyboard::mute`] (Esc bỏ lần kéo tab) | mục cùng khóa nuốt mọi lần lặp tới khi nhả hay nhấn mới; đích không đổi | không đổi | không đổi |
//! | nhả `k` ([`Keyboard::released`]) | xoá mục cùng khóa; chuyển tiếp chỉ khi đích là [`KeyDest::Forward`] | chữ của lần nhấn đó: rỗng | không đổi |
//! | `TextInput` ([`Keyboard::take_text`]) | không đổi | lấy ra: có thì theo đích (chỉ `Forward(W)` tới W), rỗng thì theo focus | không đổi |
//! | `RedrawRequested` chốt khung; `G` = widget bị xoá hoặc đặt lại, `P` = phạm vi focus mới ([`Keyboard::frame_committed`]) | `Forward(W)` hoặc `Widget(W)`, W thuộc `G` hoặc W ngoài `P` (modal mở phía trên W) → [`KeyDest::Nobody`], không hồi lại | như bảng đường phím | lấy ra và giải quyết: widget có trong cây và focus được thì nhận focus, không thì bỏ |
//! | sự kiện khác ([`Keyboard::expire_text`]) | không đổi | rỗng | nhấn nút chính vào widget focus được: huỷ |
//! | mất focus cửa sổ ([`Keyboard::window_focus_lost`]) | xoá hết | rỗng | huỷ |
//! | `UiCx::focus(id)` | không đổi | không đổi | `id` có trong cây và focus được: huỷ (và focus ngay); có trong cây mà không focus được (vô hiệu, bị cắt, ngoài phạm vi): huỷ (từ chối, không nhớ); chưa có trong cây: đặt `id` |
//! | `UiCx::{focus_next, focus_prev, blur}` | không đổi | không đổi | huỷ |
//! | `UiCx::scroll_into_view` | không đổi | không đổi | giữ yêu cầu nhưng tước quyền cuộn của nó (lời gọi cuộn sau cùng thắng) |
//!
//! Bất biến (test mô hình tham chiếu `tests/key_routing_model.rs` kiểm): lần lặp và lần nhả được chuyển tiếp
//! khi và chỉ khi lần nhấn đã được chuyển tiếp, tới đúng widget đã nhận lần nhấn (trừ khi widget đó bị xoá,
//! ra ngoài phạm vi focus vì modal mở phía trên, hoặc cửa sổ mất focus, khi đang giữ: test mô hình
//! `tests/modal_key_scope.rs` kiểm phần modal); chữ của một lần nhấn tới đúng nơi lần nhấn tới (hoặc bị bỏ cùng nó),
//! văn bản độc lập tới widget đang focus; focus đang chờ không bao giờ thắng một lần đổi focus đến sau nó.
//!
//! Giới hạn còn lại: với phím `Unidentified(0)` khóa có thêm phím logic, nên chính các phím đó mà đổi phím logic
//! giữa nhấn và nhả (Shift đổi giữa chừng trên phím ngoài bố cục US không có mã quét) thì không ghép được: lần nhả
//! bị nuốt và mục nằm lại tới lần nhấn cùng khóa kế tiếp hoặc mất focus cửa sổ. Hai phím `Unidentified(0)` cùng
//! phím logic dùng chung một mục. Mất focus cửa sổ luôn dọn sạch bảng (hệ điều hành có thể không gửi lần nhả).

use crate::engine::input::{Key, Modifiers, NamedKey, PhysicalKey};
use crate::id::{Key as WidgetKey, WidgetId};

/// Đích của một lần nhấn phím: nơi lần lặp, lần nhả và chữ đi kèm của nó tới.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum KeyDest {
    /// Chuyển tiếp cho app (`Ui::on_platform_event`) như sự kiện gửi tới widget "app đóng vai" này.
    Forward(WidgetId),
    /// Widget này tự xử lý hoặc nuốt (nút: Enter/Space kích hoạt, phím khác bị nuốt).
    Widget(WidgetId),
    /// `Ui::on_key` trả `Handled`.
    App,
    /// Lớp UI dùng để điều hướng focus (Tab/Shift+Tab, hợp phím thoát).
    Navigation,
    /// Không ai nhận (không có focus, phím điều hướng không dùng tới), hoặc widget đích bị xoá hay ra ngoài phạm vi
    /// focus (modal mở phía trên nó) khi đang giữ.
    Nobody,
}

/// Phím vật lý "không phân biệt được" của engine (xem `PhysicalKey::Unidentified`).
const UNKNOWN_PHYSICAL: PhysicalKey = PhysicalKey::Unidentified(0);

/// Khóa ghép nhấn/lặp/nhả của một phím đang giữ (xem "Ghép nhấn/lặp/nhả" ở `//!`).
#[derive(Debug, Clone, PartialEq, Eq)]
struct HeldKey {
    physical: PhysicalKey,
    /// Phím logic chuẩn hoá của lần nhấn; chỉ có khi `physical` là [`UNKNOWN_PHYSICAL`] (phím vật lý không đủ
    /// phân biệt), còn lại `None` để phím logic đổi (Shift) không làm lệch khóa.
    logical: Option<Key>,
}

impl HeldKey {
    fn of(physical: PhysicalKey, key: &Key) -> Self {
        Self {
            physical,
            logical: (physical == UNKNOWN_PHYSICAL).then(|| normalized(key)),
        }
    }
}

/// Một mục của bảng đường phím.
#[derive(Debug, Clone)]
struct KeyRoute {
    key: HeldKey,
    dest: KeyDest,
    /// Thế hệ của lần nhấn đã ghi mục.
    generation: u64,
    /// Lần lặp bị nuốt tới khi nhả, kể cả với `Ui::on_key` ([`Keyboard::mute`]); lần nhả vẫn theo `dest`.
    muted: bool,
}

/// Ô văn bản: đích của `TextInput` kế tiếp và thế hệ của lần nhấn sinh ra nó.
#[derive(Debug, Clone)]
struct TextSlot {
    dest: KeyDest,
    generation: u64,
}

/// Yêu cầu focus đang chờ (`UiCx::focus` cho widget chưa có trong cây, không phải widget có mà không focus
/// được). Mọi đường đổi focus khác huỷ nó; lần chốt khung kế tiếp lấy nó ra (áp dụng hoặc bỏ), nên nó không
/// bao giờ sống qua một khung dựng thành công.
///
/// Việc cuộn tới widget đó không nằm ở đây: `UiCx::focus` báo `ScrollIntent::KeyboardFocus` cho bộ phân xử cuộn ngay lúc
/// gọi (`crate::widgets::scroll`), nên giữa nó và `UiCx::scroll_into_view`, lời gọi sau cùng thắng.
#[derive(Debug, Clone, Default)]
pub(crate) struct PendingFocus {
    id: Option<WidgetId>,
}

impl PendingFocus {
    /// Nhớ `id` tới lần chốt khung kế tiếp (thay yêu cầu cũ).
    pub fn request(&mut self, id: WidgetId) {
        self.id = Some(id);
    }

    /// Huỷ yêu cầu đang chờ: một đường đổi focus khác vừa chạy.
    pub fn cancel(&mut self) {
        self.id = None;
    }

    /// Lấy yêu cầu ra để giải quyết khi chốt khung.
    pub fn take(&mut self) -> Option<WidgetId> {
        self.id.take()
    }
}

/// Máy trạng thái bàn phím (xem `//!`).
#[derive(Debug, Clone, Default)]
pub(crate) struct Keyboard {
    routes: Vec<KeyRoute>,
    text: Option<TextSlot>,
    /// Focus đang chờ: chủ là `Keyboard`, `UiCx` mượn để đặt/huỷ.
    pub pending_focus: PendingFocus,
    /// Thế hệ của lần nhấn gần nhất.
    generation: u64,
}

impl Keyboard {
    fn next_generation(&mut self) -> u64 {
        self.generation = self.generation.wrapping_add(1);
        self.generation
    }

    fn arm_text(&mut self, key: &Key, modifiers: Modifiers, dest: KeyDest, generation: u64) {
        self.text = may_produce_text(key, modifiers).then_some(TextSlot { dest, generation });
    }

    fn find(&self, held: &HeldKey) -> Option<usize> {
        self.routes.iter().position(|route| route.key == *held)
    }

    /// Lần nhấn (không lặp) `key` ở phím vật lý `physical` vừa được xử lý xong với đích `dest`: ghi (hoặc ghi đè)
    /// mục của phím và nạp ô văn bản nếu phím có thể sinh chữ.
    pub fn pressed(
        &mut self,
        physical: PhysicalKey,
        key: &Key,
        modifiers: Modifiers,
        dest: KeyDest,
    ) {
        let generation = self.next_generation();
        self.arm_text(key, modifiers, dest.clone(), generation);
        let held = HeldKey::of(physical, key);
        match self.find(&held) {
            Some(pos) => {
                let route = &mut self.routes[pos];
                route.dest = dest;
                route.generation = generation;
                route.muted = false;
            }
            None => self.routes.push(KeyRoute {
                key: held,
                dest,
                generation,
                muted: false,
            }),
        }
    }

    /// Đích của lần lặp `key` ở phím vật lý `physical`: đích mà lần nhấn của phím đó đã nhận (phím logic của
    /// lần lặp có thể khác lần nhấn); [`KeyDest::Nobody`] nếu không có mục (lần lặp không có lần nhấn: không ai
    /// nhận).
    pub fn route_of(&self, physical: PhysicalKey, key: &Key) -> KeyDest {
        self.find(&HeldKey::of(physical, key))
            .map_or(KeyDest::Nobody, |pos| self.routes[pos].dest.clone())
    }

    /// Phím đang giữ đã bị lớp UI lấy hẳn (Esc bỏ lần kéo tab): mọi lần lặp tới khi nhả bị nuốt. Không có mục thì không làm
    /// gì.
    pub fn mute(&mut self, physical: PhysicalKey, key: &Key) {
        if let Some(pos) = self.find(&HeldKey::of(physical, key)) {
            self.routes[pos].muted = true;
        }
    }

    /// Lần lặp `key` ở phím vật lý `physical` có bị [`Keyboard::mute`] nuốt không.
    pub fn is_muted(&self, physical: PhysicalKey, key: &Key) -> bool {
        self.find(&HeldKey::of(physical, key))
            .is_some_and(|pos| self.routes[pos].muted)
    }

    /// Lần lặp `key` ở phím vật lý `physical` vừa được xử lý với đích `dest` (đích của mục, hoặc
    /// [`KeyDest::App`] nếu `on_key` dùng lần lặp): bảng không đổi, ô văn bản nạp theo lần lặp.
    pub fn repeated(
        &mut self,
        physical: PhysicalKey,
        key: &Key,
        modifiers: Modifiers,
        dest: KeyDest,
    ) {
        let generation = match self.find(&HeldKey::of(physical, key)) {
            Some(pos) => self.routes[pos].generation,
            None => self.next_generation(),
        };
        self.arm_text(key, modifiers, dest, generation);
    }

    /// Lần nhả `key` ở phím vật lý `physical`: xoá mục và trả đích của lần nhấn ([`KeyDest::Nobody`] nếu không có
    /// mục). Chữ của lần nhấn đó (nếu ô còn giữ) cũng hết.
    pub fn released(&mut self, physical: PhysicalKey, key: &Key) -> KeyDest {
        let Some(pos) = self.find(&HeldKey::of(physical, key)) else {
            return KeyDest::Nobody;
        };
        let route = self.routes.swap_remove(pos);
        if self
            .text
            .as_ref()
            .is_some_and(|slot| slot.generation == route.generation)
        {
            self.text = None;
        }
        route.dest
    }

    /// `TextInput` kế tiếp là chữ của lần nhấn vừa rồi (không phải văn bản độc lập).
    pub fn has_text(&self) -> bool {
        self.text.is_some()
    }

    /// `TextInput`: lấy ô văn bản ra. `Some(đích)` nếu đó là chữ của lần nhấn vừa rồi; `None` nếu là văn bản
    /// độc lập (theo focus).
    pub fn take_text(&mut self) -> Option<KeyDest> {
        self.text.take().map(|slot| slot.dest)
    }

    /// Một sự kiện khác `TextInput` và `RedrawRequested` tới: ô văn bản hết hạn.
    pub fn expire_text(&mut self) {
        self.text = None;
    }

    /// Một khung vừa chốt: đích `W` trong `gone` (bị xoá hoặc đặt lại) hoặc không còn `in_scope` (ra ngoài phạm vi
    /// focus mới: modal vừa mở phía trên nó) không còn là đích, dù đích đó là [`KeyDest::Forward`] hay
    /// [`KeyDest::Widget`] (lần lặp của `Widget` còn cuộn `ScrollView`, U7). Phím đang giữ và chữ chờ của chúng chuyển
    /// sang "không ai nhận", vĩnh viễn cho lần nhấn đó (lần lặp, chữ và lần nhả bị nuốt: app đã tự bỏ widget hoặc tự phủ
    /// modal lên nó; widget mới trùng id chưa từng thấy lần nhấn; modal đóng lại cũng không hồi đường phím, nên
    /// `ScrollView` nền đang được giữ phím cuộn không cuộn tiếp sau khi modal đóng).
    pub fn frame_committed(&mut self, gone: &[WidgetId], in_scope: impl Fn(&WidgetId) -> bool) {
        let forget = |dest: &mut KeyDest| {
            if matches!(dest, KeyDest::Forward(target) | KeyDest::Widget(target)
                if gone.contains(target) || !in_scope(target))
            {
                *dest = KeyDest::Nobody;
            }
        };
        for route in &mut self.routes {
            forget(&mut route.dest);
        }
        if let Some(slot) = &mut self.text {
            forget(&mut slot.dest);
        }
    }

    /// Cửa sổ mất focus: lần nhả của các phím đang giữ có thể không bao giờ tới; yêu cầu focus đang chờ bị huỷ.
    pub fn window_focus_lost(&mut self) {
        self.routes.clear();
        self.text = None;
        self.pending_focus.cancel();
    }
}

/// Phím ký tự đổi sang chữ thường: với phím vật lý `Unidentified(0)`, nhấn `P` (Shift giữ) rồi nhả `p` (Shift
/// đã thả) vẫn là một phím.
fn normalized(key: &Key) -> Key {
    match key {
        Key::Character(c) => Key::Character(c.to_lowercase()),
        other => other.clone(),
    }
}

/// Lần nhấn này có thể kèm `TextInput` không. Bảo thủ theo bộ lọc `key_text` của engine: phím ký tự, Space và
/// phím chưa nhận diện (có thể là phím chết hay phím lạ có chữ) có thể sinh chữ, trừ khi kèm Ctrl mà không Alt
/// (phím tắt; Ctrl+Alt là AltGr nên vẫn có chữ) hoặc Logo. Phím có tên khác chỉ sinh ký tự điều khiển, bị
/// engine bỏ. Đoán thừa (nạp ô mà không có chữ tới) vô hại: ô hết hạn ở sự kiện kế tiếp. Alt không kèm Ctrl là
/// một trường hợp đoán thừa như vậy: ngoài macOS engine không phát chữ cho nó.
fn may_produce_text(key: &Key, modifiers: Modifiers) -> bool {
    let shortcut = (modifiers.ctrl && !modifiers.alt) || modifiers.logo;
    let texty = matches!(
        key,
        Key::Character(_) | Key::Unidentified | Key::Named(NamedKey::Space)
    );
    texty && !shortcut
}

/// Thứ tự focus (duyệt trước, chỉ widget focus được trong phạm vi) của một khung. Yêu cầu focus đang chờ
/// không nằm ở đây mà ở [`Keyboard`] (sống qua các khung, có một chủ).
#[derive(Debug, Clone, Default)]
pub(crate) struct FocusIndex {
    order: Vec<WidgetId>,
    /// Widget nằm trong hàng của một danh sách (widget trong ô của bảng): (chỉ số trong `order`, danh sách, khoá của hàng), tăng dần.
    /// Chúng focus được như mọi widget, nhưng Tab chỉ dừng ở các widget của hàng hoạt động.
    rows: Vec<(usize, WidgetId, WidgetKey)>,
    /// Cùng thứ tự với `order`: widget không có vùng thấy được ở khung đó (đã cuộn khuất). Rỗng khi không widget nào khuất,
    /// để khung thường không cấp phát (ui#108).
    hidden: Vec<bool>,
}

impl FocusIndex {
    /// `order`: widget focus được của khung, theo thứ tự cây (`dispatch` tính).
    pub fn new(order: Vec<WidgetId>) -> Self {
        let rows = Vec::new();
        let hidden = Vec::new();
        Self {
            order,
            rows,
            hidden,
        }
    }

    /// Ghi các widget nằm trong hàng của danh sách (xem `rows`; theo thứ tự `order`).
    pub fn with_rows(self, rows: Vec<(usize, WidgetId, WidgetKey)>) -> Self {
        Self { rows, ..self }
    }

    /// Tab dừng được ở `order[at]`: nó không nằm trong hàng nào, hay `active(danh sách, khoá hàng)`.
    fn stops_at(&self, at: usize, active: impl Fn(&WidgetId, &WidgetKey) -> bool) -> bool {
        let found = self.rows.binary_search_by_key(&at, |row| row.0);
        found.map_or(true, |i| active(&self.rows[i].1, &self.rows[i].2))
    }

    /// Đánh dấu widget thứ `i` đã cuộn khuất khi `hidden[i]` (cùng độ dài với thứ tự focus, hoặc rỗng: không ai khuất).
    #[must_use]
    pub fn with_hidden(self, hidden: Vec<bool>) -> Self {
        debug_assert!(hidden.is_empty() || hidden.len() == self.order.len());
        Self { hidden, ..self }
    }

    /// `id` focus được nhưng đã cuộn khuất: phải cuộn thì mới thấy (ui#95).
    pub fn is_hidden(&self, id: &WidgetId) -> bool {
        self.order
            .iter()
            .zip(&self.hidden)
            .any(|(other, &hidden)| hidden && other == id)
    }

    #[cfg(test)]
    pub fn hidden_capacity(&self) -> usize {
        self.hidden.capacity()
    }

    #[cfg(test)]
    pub fn order(&self) -> &[WidgetId] {
        &self.order
    }

    pub fn contains(&self, id: &WidgetId) -> bool {
        self.order.contains(id)
    }

    /// Widget kế tiếp (hoặc trước đó) theo thứ tự cây, quay vòng, bỏ qua widget của hàng không hoạt động (`active(danh sách, khoá
    /// hàng)`). Không có `current` (hoặc nằm ngoài phạm vi): tiến thì lấy đầu, lùi thì lấy cuối. Chỉ có `current` thì là chính nó.
    pub fn step(
        &self,
        current: Option<&WidgetId>,
        backwards: bool,
        active: impl Fn(&WidgetId, &WidgetKey) -> bool,
    ) -> Option<&WidgetId> {
        let n = self.order.len();
        let pos = current.and_then(|c| self.order.iter().position(|id| id == c));
        let next = (0..n)
            .map(|k| match (pos, backwards) {
                (Some(p), false) => (p + 1 + k) % n,
                (Some(p), true) => (p + n - 1 + n - k) % n,
                (None, false) => k,
                (None, true) => n - 1 - k,
            })
            .find(|&at| Some(at) == pos || self.stops_at(at, &active));
        next.map(|at| &self.order[at])
    }

    /// Widget focus được kế tiếp nằm ngoài cây con của `current` (quay vòng, bỏ qua như [`Self::step`]); `None` nếu không còn ai
    /// khác.
    pub fn skip_subtree(
        &self,
        current: &WidgetId,
        active: impl Fn(&WidgetId, &WidgetKey) -> bool,
    ) -> Option<&WidgetId> {
        let n = self.order.len();
        let Some(pos) = self.order.iter().position(|id| id == current) else {
            return self.step(Some(current), false, active);
        };
        (1..n)
            .map(|k| (pos + k) % n)
            .find(|&at| !self.order[at].is_descendant_of(current) && self.stops_at(at, &active))
            .map(|at| &self.order[at])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: PhysicalKey = PhysicalKey::KeyA;
    const B: PhysicalKey = PhysicalKey::KeyB;
    const ONE: PhysicalKey = PhysicalKey::Digit1;

    fn w(n: usize) -> WidgetId {
        WidgetId::root().positional_child(n)
    }

    fn ch(c: &str) -> Key {
        Key::Character(c.into())
    }

    fn none() -> Modifiers {
        Modifiers::default()
    }

    // Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
    #[allow(clippy::field_reassign_with_default)]
    fn mods(ctrl: bool, alt: bool, logo: bool) -> Modifiers {
        let mut m = Modifiers::default();
        m.ctrl = ctrl;
        m.alt = alt;
        m.logo = logo;
        m
    }

    #[allow(clippy::field_reassign_with_default)]
    fn shift() -> Modifiers {
        let mut m = Modifiers::default();
        m.shift = true;
        m
    }

    #[test]
    fn only_text_keys_without_shortcut_modifiers_may_produce_text() {
        let none = Modifiers::default();
        assert!(may_produce_text(&ch("a"), none));
        assert!(may_produce_text(&Key::Named(NamedKey::Space), none));
        assert!(may_produce_text(&Key::Unidentified, none));
        assert!(!may_produce_text(&Key::Named(NamedKey::Tab), none));
        assert!(!may_produce_text(&Key::Named(NamedKey::Enter), none));
        assert!(!may_produce_text(&ch("k"), mods(true, false, false)));
        assert!(may_produce_text(&ch("k"), mods(true, true, false)), "AltGr");
        assert!(!may_produce_text(&ch("k"), mods(false, false, true)));
    }

    #[test]
    fn every_press_records_a_route_and_release_returns_it() {
        let mut kb = Keyboard::default();
        kb.pressed(A, &ch("a"), none(), KeyDest::Widget(w(1)));
        assert_eq!(
            kb.route_of(A, &ch("A")),
            KeyDest::Widget(w(1)),
            "chữ hoa cùng phím"
        );
        assert_eq!(kb.released(A, &ch("a")), KeyDest::Widget(w(1)));
        assert_eq!(kb.route_of(A, &ch("a")), KeyDest::Nobody, "đã nhả");
        assert_eq!(kb.released(A, &ch("a")), KeyDest::Nobody, "nhả lạc");
    }

    #[test]
    fn a_new_press_overwrites_the_route_of_a_key_whose_release_was_lost() {
        let mut kb = Keyboard::default();
        kb.pressed(A, &ch("a"), none(), KeyDest::Forward(w(1)));
        let first = kb.generation;
        kb.pressed(A, &ch("a"), none(), KeyDest::Widget(w(2)));
        assert!(kb.generation > first);
        assert_eq!(kb.routes.len(), 1);
        assert_eq!(kb.routes[0].generation, kb.generation);
        assert_eq!(kb.released(A, &ch("a")), KeyDest::Widget(w(2)));
    }

    #[test]
    fn the_text_slot_holds_one_text_of_a_text_key_and_expires() {
        let mut kb = Keyboard::default();
        kb.pressed(A, &ch("a"), none(), KeyDest::Forward(w(1)));
        assert_eq!(kb.take_text(), Some(KeyDest::Forward(w(1))));
        assert_eq!(kb.take_text(), None, "một lần nhấn, một chuỗi chữ");
        kb.pressed(
            PhysicalKey::Tab,
            &Key::Named(NamedKey::Tab),
            none(),
            KeyDest::Navigation,
        );
        assert_eq!(kb.take_text(), None, "phím không sinh chữ không để lại gì");
        kb.pressed(B, &ch("b"), none(), KeyDest::Widget(w(2)));
        kb.expire_text();
        assert_eq!(kb.take_text(), None, "hết hạn ở sự kiện khác");
    }

    #[test]
    fn a_repeat_uses_the_route_or_nobody_and_arms_its_own_text() {
        let mut kb = Keyboard::default();
        kb.pressed(A, &ch("a"), none(), KeyDest::Forward(w(1)));
        kb.expire_text();
        let dest = kb.route_of(A, &ch("a"));
        kb.repeated(A, &ch("a"), none(), dest);
        assert_eq!(kb.take_text(), Some(KeyDest::Forward(w(1))));
        kb.repeated(A, &ch("a"), none(), KeyDest::App);
        assert_eq!(kb.take_text(), Some(KeyDest::App), "on_key dùng lần lặp");
        assert_eq!(
            kb.route_of(PhysicalKey::KeyZ, &ch("z")),
            KeyDest::Nobody,
            "lặp không có lần nhấn"
        );
    }

    #[test]
    fn releasing_a_key_drops_the_text_of_its_press_only() {
        let mut kb = Keyboard::default();
        kb.pressed(A, &ch("a"), none(), KeyDest::Forward(w(1)));
        kb.pressed(B, &ch("b"), none(), KeyDest::Forward(w(1)));
        kb.released(A, &ch("a"));
        assert_eq!(kb.take_text(), Some(KeyDest::Forward(w(1))), "ô là của `b`");
        kb.pressed(PhysicalKey::KeyC, &ch("c"), none(), KeyDest::Forward(w(1)));
        kb.released(PhysicalKey::KeyC, &ch("c"));
        assert_eq!(kb.take_text(), None);
    }

    #[test]
    fn a_committed_frame_forgets_removed_forward_targets() {
        let mut kb = Keyboard::default();
        kb.pressed(A, &ch("a"), none(), KeyDest::Forward(w(1)));
        kb.pressed(B, &ch("b"), none(), KeyDest::Forward(w(2)));
        kb.frame_committed(&[w(2)], |_| true);
        assert_eq!(kb.take_text(), Some(KeyDest::Nobody));
        assert_eq!(kb.route_of(A, &ch("a")), KeyDest::Forward(w(1)));
        assert_eq!(kb.released(B, &ch("b")), KeyDest::Nobody);
    }

    /// Review overlay-r3 (chặn): đích chuyển tiếp ra ngoài phạm vi focus mới (modal mở phía trên) cũng bị quên,
    /// và không hồi lại khi nó vào phạm vi ở khung sau (modal đóng).
    #[test]
    fn a_committed_frame_forgets_forward_targets_that_left_the_focus_scope() {
        let mut kb = Keyboard::default();
        kb.pressed(PhysicalKey::KeyC, &ch("c"), none(), KeyDest::Widget(w(1)));
        kb.pressed(A, &ch("a"), none(), KeyDest::Forward(w(1)));
        kb.pressed(B, &ch("b"), none(), KeyDest::Forward(w(2)));
        kb.frame_committed(&[], |id| *id != w(2));
        assert_eq!(kb.take_text(), Some(KeyDest::Nobody), "chữ chờ của `b`");
        assert_eq!(kb.route_of(A, &ch("a")), KeyDest::Forward(w(1)));
        assert_eq!(kb.route_of(B, &ch("b")), KeyDest::Nobody);
        assert_eq!(
            kb.route_of(PhysicalKey::KeyC, &ch("c")),
            KeyDest::Widget(w(1)),
            "đích `Widget` còn trong phạm vi giữ nguyên"
        );
        kb.frame_committed(&[], |_| true);
        assert_eq!(kb.route_of(B, &ch("b")), KeyDest::Nobody, "không hồi lại");
        assert_eq!(kb.released(B, &ch("b")), KeyDest::Nobody);
    }

    /// Gộp U7 × U-OVERLAY: đích `Widget` (lần lặp của nó còn cuộn `ScrollView`) ra ngoài phạm vi focus mới cũng bị quên
    /// vĩnh viễn, như đích chuyển tiếp; đích `Widget` trong phạm vi giữ nguyên.
    #[test]
    fn a_committed_frame_forgets_widget_targets_that_left_the_focus_scope() {
        let mut kb = Keyboard::default();
        kb.pressed(A, &ch("a"), none(), KeyDest::Widget(w(1)));
        kb.pressed(B, &ch("b"), none(), KeyDest::Widget(w(2)));
        kb.frame_committed(&[], |id| *id != w(2));
        assert_eq!(kb.route_of(A, &ch("a")), KeyDest::Widget(w(1)));
        assert_eq!(kb.route_of(B, &ch("b")), KeyDest::Nobody);
        kb.frame_committed(&[], |_| true);
        assert_eq!(kb.route_of(B, &ch("b")), KeyDest::Nobody, "không hồi lại");
        assert_eq!(kb.released(B, &ch("b")), KeyDest::Nobody);
    }

    #[test]
    fn losing_window_focus_clears_routes_text_and_the_pending_focus() {
        let mut kb = Keyboard::default();
        kb.pressed(A, &ch("a"), none(), KeyDest::Forward(w(1)));
        kb.pending_focus.request(w(3));
        kb.window_focus_lost();
        assert_eq!(kb.route_of(A, &ch("a")), KeyDest::Nobody);
        assert_eq!(kb.take_text(), None);
        assert_eq!(kb.pending_focus.take(), None);
    }

    /// Codex u6-r4 (chặn): `Shift+1` ra `"!"`, thả Shift trước, lặp và nhả ra `"1"`: cùng phím vật lý nên lặp
    /// và nhả tới đích của lần nhấn, và không còn mục mồ côi.
    #[test]
    fn a_shift_released_before_the_key_still_pairs_by_physical_key() {
        let mut kb = Keyboard::default();
        kb.pressed(ONE, &ch("!"), shift(), KeyDest::Forward(w(1)));
        assert_eq!(kb.take_text(), Some(KeyDest::Forward(w(1))));
        let dest = kb.route_of(ONE, &ch("1"));
        assert_eq!(dest, KeyDest::Forward(w(1)), "lặp sau khi thả Shift");
        kb.repeated(ONE, &ch("1"), none(), dest);
        assert_eq!(kb.take_text(), Some(KeyDest::Forward(w(1))));
        assert_eq!(kb.released(ONE, &ch("1")), KeyDest::Forward(w(1)));
        assert!(
            kb.routes.is_empty(),
            "không còn mục mồ côi: {:?}",
            kb.routes
        );
        // Chiều ngược lại: nhấn `1`, giữ Shift, nhả ra `!`.
        kb.pressed(ONE, &ch("1"), none(), KeyDest::Widget(w(2)));
        assert_eq!(kb.released(ONE, &ch("!")), KeyDest::Widget(w(2)));
        assert!(kb.routes.is_empty());
    }

    /// Lần lặp mang phím logic khác (Shift đã thả) vẫn dùng thế hệ của lần nhấn, nên lần nhả xoá chữ chờ của nó.
    #[test]
    fn a_repeat_with_another_logical_key_keeps_the_generation_of_its_press() {
        let mut kb = Keyboard::default();
        kb.pressed(ONE, &ch("!"), shift(), KeyDest::Forward(w(1)));
        kb.expire_text();
        let generation = kb.generation;
        kb.repeated(ONE, &ch("1"), none(), KeyDest::Forward(w(1)));
        assert_eq!(kb.generation, generation, "lặp không cấp thế hệ mới");
        kb.released(ONE, &ch("1"));
        assert_eq!(kb.take_text(), None, "chữ của lần lặp hết cùng lần nhả");
    }

    #[test]
    fn the_same_logical_key_on_two_physical_keys_has_two_routes() {
        let mut kb = Keyboard::default();
        let enter = Key::Named(NamedKey::Enter);
        kb.pressed(PhysicalKey::Enter, &enter, none(), KeyDest::Forward(w(1)));
        kb.pressed(
            PhysicalKey::NumpadEnter,
            &enter,
            none(),
            KeyDest::Widget(w(2)),
        );
        assert_eq!(kb.routes.len(), 2);
        assert_eq!(
            kb.released(PhysicalKey::Enter, &enter),
            KeyDest::Forward(w(1))
        );
        assert_eq!(
            kb.route_of(PhysicalKey::NumpadEnter, &enter),
            KeyDest::Widget(w(2))
        );
    }

    /// Codex u6-r4 (chặn): các phím `Unidentified` có mã quét không dùng chung một mục; `Unnamed(n)` và
    /// `Unidentified(n)` là hai phím khác nhau.
    #[test]
    fn unidentified_keys_with_scan_codes_have_their_own_routes() {
        let mut kb = Keyboard::default();
        let (p57, p58) = (PhysicalKey::Unidentified(57), PhysicalKey::Unidentified(58));
        kb.pressed(p57, &Key::Unidentified, none(), KeyDest::Forward(w(1)));
        kb.pressed(p58, &Key::Unidentified, none(), KeyDest::Forward(w(2)));
        assert_eq!(kb.routes.len(), 2);
        assert_eq!(kb.released(p57, &Key::Unidentified), KeyDest::Forward(w(1)));
        assert_eq!(kb.route_of(p58, &Key::Unidentified), KeyDest::Forward(w(2)));
        assert_eq!(kb.released(p58, &Key::Unidentified), KeyDest::Forward(w(2)));
        assert!(kb.routes.is_empty());
        let unnamed = PhysicalKey::Unnamed(7);
        let unidentified = PhysicalKey::Unidentified(7);
        kb.pressed(unnamed, &Key::Unidentified, none(), KeyDest::Forward(w(1)));
        kb.pressed(
            unidentified,
            &Key::Unidentified,
            none(),
            KeyDest::Forward(w(2)),
        );
        assert_eq!(
            kb.released(unnamed, &Key::Unidentified),
            KeyDest::Forward(w(1))
        );
        assert_eq!(
            kb.released(unidentified, &Key::Unidentified),
            KeyDest::Forward(w(2))
        );
    }

    /// `Unidentified(0)` không phân biệt phím: khóa so thêm phím logic chuẩn hoá. Giới hạn đã ghi: đổi phím
    /// logic giữa nhấn và nhả trên chính phím đó thì không ghép được.
    #[test]
    fn unidentified_zero_also_compares_the_logical_key() {
        let mut kb = Keyboard::default();
        let zero = PhysicalKey::Unidentified(0);
        kb.pressed(zero, &ch("ж"), none(), KeyDest::Forward(w(1)));
        kb.pressed(zero, &ch("ф"), none(), KeyDest::Forward(w(2)));
        assert_eq!(
            kb.routes.len(),
            2,
            "hai phím logic khác nhau không chung mục"
        );
        assert_eq!(
            kb.released(zero, &ch("Ж")),
            KeyDest::Forward(w(1)),
            "chữ hoa cùng phím logic"
        );
        assert_eq!(kb.route_of(zero, &ch("ф")), KeyDest::Forward(w(2)));
        assert_eq!(kb.released(zero, &ch("ф")), KeyDest::Forward(w(2)));
        assert!(kb.routes.is_empty());
        kb.pressed(zero, &ch("x"), none(), KeyDest::Forward(w(1)));
        assert_eq!(
            kb.released(zero, &ch("y")),
            KeyDest::Nobody,
            "giới hạn đã ghi"
        );
        assert_eq!(kb.routes.len(), 1);
    }

    /// Mất focus cửa sổ giữa lúc giữ `!`: lần nhả `1` tới sau đó không có mục (bị nuốt), bảng sạch, và lần nhấn
    /// mới sau khi có lại focus ghi mục mới.
    #[test]
    fn losing_window_focus_mid_hold_forgets_the_shifted_press() {
        let mut kb = Keyboard::default();
        kb.pressed(ONE, &ch("!"), shift(), KeyDest::Forward(w(1)));
        kb.window_focus_lost();
        assert!(kb.routes.is_empty());
        assert_eq!(kb.released(ONE, &ch("1")), KeyDest::Nobody);
        kb.pressed(ONE, &ch("1"), none(), KeyDest::Forward(w(2)));
        assert_eq!(kb.released(ONE, &ch("1")), KeyDest::Forward(w(2)));
        assert!(kb.routes.is_empty());
    }
}
