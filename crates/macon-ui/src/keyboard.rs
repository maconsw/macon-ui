//! Máy trạng thái bàn phím của lớp UI: phím đang giữ đi đâu, `TextInput` kế tiếp thuộc lần nhấn nào, và yêu
//! cầu focus đang chờ.
//!
//! Mô-đun riêng tư của crate. [`Keyboard`] là chủ **duy nhất** của ba trạng thái dưới đây (nằm trong
//! `InputState` của `dispatch`); `dispatch`, `UiApp` và `UiCx` chỉ đổi chúng qua các hàm chuyển của
//! [`Keyboard`] và [`PendingFocus`], không ai tự đọc focus hiện tại để đoán đích của một phím đang giữ.
//!
//! # Trạng thái
//!
//! - **Bảng đường phím**: với mỗi phím đang giữ (khóa: phím đã chuẩn hoá chữ thường, xem [`normalized`]),
//!   một mục gồm **đích** ([`KeyDest`]) và **thế hệ** (số thứ tự của lần nhấn đã ghi mục). MỌI lần nhấn
//!   không phải lặp ghi một mục, kể cả khi bị nút nuốt, bị `Ui::on_key` dùng, bị điều hướng dùng hay không ai
//!   nhận: lần lặp và lần nhả của phím luôn tra bảng, không bao giờ tra focus lúc chúng tới.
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
//! Engine (rev đang ghim, winit 0.30) **bảo đảm**: `Key` nhấn rồi ngay sau đó `TextInput` lấy từ `KeyEvent.text`
//! của cùng phím. Engine **không bảo đảm** thứ tự giữa `Ime::Commit` (cũng tới dưới dạng `TextInput`, không gắn
//! nguồn) và `Key` của phím làm IME chốt chữ: trên Windows thứ tự đó do `TranslateMessage` và IME quyết định,
//! và chính engine ghi là chưa kiểm (`TextDedup`). Phím mà IME xử lý tới dưới dạng `Key::Unidentified` không chữ
//! (winit: `VK_PROCESSKEY` → `NamedKey::Process`, tên mà engine không có nên đổi thành `Unidentified`). Lớp UI
//! quy định:
//! - commit tới **trước** `Key` của phím chốt, sau một sự kiện khác, hay sau một phím có tên không sinh chữ
//!   (Enter, Tab...): văn bản độc lập, tới widget đang focus lúc nó tới;
//! - commit tới **ngay sau** một lần nhấn có thể sinh chữ mà không ra chữ (gồm `Unidentified` của IME): coi là
//!   chữ của lần nhấn đó, đi theo đích của lần nhấn: tới widget "app đóng vai" đã nhận lần nhấn kể cả khi app vừa
//!   đổi focus lúc nhận nó; bị bỏ nếu lần nhấn bị nuốt (`on_key` trả `Handled`, nút, không ai nhận).
//!
//! Khi app không đổi focus giữa chừng, hai thứ tự cho cùng đích (widget đang focus đã nhận lần nhấn). Phân biệt
//! chắc chắn chữ của phím với chữ IME cần engine gắn nguồn cho `TextInput` (việc engine `E-TEXT-SRC` trong
//! `changes/U6.md`); thứ tự thật trên Windows chưa kiểm trên máy thật.
//!
//! # Bảng chuyển
//!
//! | Sự kiện | Bảng đường phím | Ô văn bản | Focus đang chờ |
//! |---|---|---|---|
//! | nhấn `k` (không lặp), xử lý xong với đích `d` ([`Keyboard::pressed`]) | `k → (d, thế hệ mới)`, ghi đè mục cũ (lần nhả trước bị mất) | `(d, thế hệ)` nếu `k` có thể sinh chữ, không thì rỗng | Tab, Shift+Tab, hợp phím thoát: huỷ |
//! | lặp `k` ([`Keyboard::route_of`] rồi [`Keyboard::repeated`]) | không đổi; đích của lần lặp là đích của mục (không có mục: [`KeyDest::Nobody`]), trừ khi `on_key` dùng lần lặp ([`KeyDest::App`]) | đích của lần lặp nếu `k` có thể sinh chữ, không thì rỗng | mục là [`KeyDest::Navigation`]: điều hướng lại, huỷ |
//! | nhả `k` ([`Keyboard::released`]) | xoá mục; chuyển tiếp chỉ khi đích là [`KeyDest::Forward`] | rỗng | không đổi |
//! | `TextInput` ([`Keyboard::take_text`]) | không đổi | lấy ra: có thì theo đích (chỉ `Forward(W)` tới W), rỗng thì theo focus | không đổi |
//! | `RedrawRequested` chốt khung; `G` = widget bị xoá hoặc đặt lại ([`Keyboard::frame_committed`]) | `Forward(W)`, W thuộc `G` → [`KeyDest::Nobody`] | như bảng đường phím | lấy ra và giải quyết: widget có trong cây và focus được thì nhận focus, không thì bỏ |
//! | sự kiện khác ([`Keyboard::expire_text`]) | không đổi | rỗng | nhấn nút chính vào widget focus được: huỷ |
//! | mất focus cửa sổ ([`Keyboard::window_focus_lost`]) | xoá hết | rỗng | huỷ |
//! | `UiCx::focus(id)` | không đổi | không đổi | `id` có trong cây và focus được: huỷ (và focus ngay); có trong cây mà không focus được (vô hiệu, bị cắt, ngoài phạm vi): huỷ (từ chối, không nhớ); chưa có trong cây: đặt `id` |
//! | `UiCx::{focus_next, focus_prev, blur}` | không đổi | không đổi | huỷ |
//!
//! Bất biến (test mô hình tham chiếu `tests/key_routing_model.rs` kiểm): lần lặp và lần nhả được chuyển tiếp
//! khi và chỉ khi lần nhấn đã được chuyển tiếp, tới đúng widget đã nhận lần nhấn (trừ khi widget đó bị xoá,
//! hoặc cửa sổ mất focus, khi đang giữ); chữ của một lần nhấn tới đúng nơi lần nhấn tới (hoặc bị bỏ cùng nó),
//! văn bản độc lập tới widget đang focus; focus đang chờ không bao giờ thắng một lần đổi focus đến sau nó.
//!
//! Giới hạn: engine (rev đang ghim) chưa báo phím vật lý, nên khóa là phím logic chuẩn hoá chữ thường (`P` rồi
//! `p` là một phím; `!` rồi `1` khi thả Shift trước là hai phím, mục của `!` nằm lại tới lần nhấn `!` kế tiếp
//! hoặc mất focus cửa sổ). Sửa khi engine có phím vật lý (việc `U6-KEY-PHYS` trong `changes/U6.md`).

use crate::engine::input::{Key, Modifiers, NamedKey};
use crate::id::WidgetId;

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
    /// Không ai nhận (không có focus, phím điều hướng không dùng tới), hoặc widget đích bị xoá khi đang giữ.
    Nobody,
}

/// Một mục của bảng đường phím.
#[derive(Debug, Clone)]
struct KeyRoute {
    key: Key,
    dest: KeyDest,
    /// Thế hệ của lần nhấn đã ghi mục.
    generation: u64,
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
#[derive(Debug, Clone, Default)]
pub(crate) struct PendingFocus(Option<WidgetId>);

impl PendingFocus {
    /// Nhớ `id` tới lần chốt khung kế tiếp (thay yêu cầu cũ).
    pub fn request(&mut self, id: WidgetId) {
        self.0 = Some(id);
    }

    /// Huỷ yêu cầu đang chờ: một đường đổi focus khác vừa chạy.
    pub fn cancel(&mut self) {
        self.0 = None;
    }

    /// Lấy yêu cầu ra để giải quyết khi chốt khung.
    pub fn take(&mut self) -> Option<WidgetId> {
        self.0.take()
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

    /// Lần nhấn (không lặp) `key` vừa được xử lý xong với đích `dest`: ghi (hoặc ghi đè) mục của phím và nạp ô
    /// văn bản nếu phím có thể sinh chữ.
    pub fn pressed(&mut self, key: &Key, modifiers: Modifiers, dest: KeyDest) {
        let generation = self.next_generation();
        let key = normalized(key);
        self.arm_text(&key, modifiers, dest.clone(), generation);
        match self.routes.iter_mut().find(|route| route.key == key) {
            Some(route) => {
                route.dest = dest;
                route.generation = generation;
            }
            None => self.routes.push(KeyRoute {
                key,
                dest,
                generation,
            }),
        }
    }

    /// Đích của lần lặp `key`: đích mà lần nhấn của nó đã nhận; [`KeyDest::Nobody`] nếu không có mục (lần lặp
    /// không có lần nhấn: không ai nhận).
    pub fn route_of(&self, key: &Key) -> KeyDest {
        let key = normalized(key);
        self.routes
            .iter()
            .find(|route| route.key == key)
            .map_or(KeyDest::Nobody, |route| route.dest.clone())
    }

    /// Lần lặp `key` vừa được xử lý với đích `dest` (đích của mục, hoặc [`KeyDest::App`] nếu `on_key` dùng lần
    /// lặp): bảng không đổi, ô văn bản nạp theo lần lặp.
    pub fn repeated(&mut self, key: &Key, modifiers: Modifiers, dest: KeyDest) {
        let key = normalized(key);
        let generation = match self.routes.iter().find(|route| route.key == key) {
            Some(route) => route.generation,
            None => self.next_generation(),
        };
        self.arm_text(&key, modifiers, dest, generation);
    }

    /// Lần nhả `key`: xoá mục và trả đích của lần nhấn ([`KeyDest::Nobody`] nếu không có mục). Chữ của lần
    /// nhấn đó (nếu ô còn giữ) cũng hết.
    pub fn released(&mut self, key: &Key) -> KeyDest {
        let key = normalized(key);
        let Some(pos) = self.routes.iter().position(|route| route.key == key) else {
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

    /// `TextInput`: lấy ô văn bản ra. `Some(đích)` nếu đó là chữ của lần nhấn vừa rồi; `None` nếu là văn bản
    /// độc lập (theo focus).
    pub fn take_text(&mut self) -> Option<KeyDest> {
        self.text.take().map(|slot| slot.dest)
    }

    /// Một sự kiện khác `TextInput` và `RedrawRequested` tới: ô văn bản hết hạn.
    pub fn expire_text(&mut self) {
        self.text = None;
    }

    /// Một khung vừa chốt: widget trong `gone` (bị xoá hoặc đặt lại) không còn là đích. Phím đang giữ và chữ
    /// chờ của chúng chuyển sang "không ai nhận" (lần nhả bị nuốt: app đã tự bỏ widget; widget mới trùng id
    /// chưa từng thấy lần nhấn).
    pub fn frame_committed(&mut self, gone: &[WidgetId]) {
        let forget = |dest: &mut KeyDest| {
            if matches!(dest, KeyDest::Forward(target) if gone.contains(target)) {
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

/// Phím ký tự đổi sang chữ thường: nhấn `P` (Shift giữ) rồi nhả `p` (Shift đã thả) vẫn là một phím.
fn normalized(key: &Key) -> Key {
    match key {
        Key::Character(c) => Key::Character(c.to_lowercase()),
        other => other.clone(),
    }
}

/// Lần nhấn này có thể kèm `TextInput` không. Bảo thủ theo bộ lọc `key_text` của engine: phím ký tự, Space và
/// phím chưa nhận diện (có thể là phím chết hay phím lạ có chữ) có thể sinh chữ, trừ khi kèm Ctrl mà không Alt
/// (phím tắt; Ctrl+Alt là AltGr nên vẫn có chữ) hoặc Logo. Phím có tên khác chỉ sinh ký tự điều khiển, bị
/// engine bỏ. Đoán thừa (nạp ô mà không có chữ tới) vô hại: ô hết hạn ở sự kiện kế tiếp.
fn may_produce_text(key: &Key, modifiers: Modifiers) -> bool {
    let shortcut = (modifiers.ctrl && !modifiers.alt) || modifiers.logo;
    let texty = matches!(
        key,
        Key::Character(_) | Key::Unidentified | Key::Named(NamedKey::Space)
    );
    texty && !shortcut
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(n: usize) -> WidgetId {
        WidgetId::root().positional_child(n)
    }

    fn ch(c: &str) -> Key {
        Key::Character(c.into())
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
        kb.pressed(&ch("a"), Modifiers::default(), KeyDest::Widget(w(1)));
        assert_eq!(
            kb.route_of(&ch("A")),
            KeyDest::Widget(w(1)),
            "chữ hoa cùng phím"
        );
        assert_eq!(kb.released(&ch("a")), KeyDest::Widget(w(1)));
        assert_eq!(kb.route_of(&ch("a")), KeyDest::Nobody, "đã nhả");
        assert_eq!(kb.released(&ch("a")), KeyDest::Nobody, "nhả lạc");
    }

    #[test]
    fn a_new_press_overwrites_the_route_of_a_key_whose_release_was_lost() {
        let mut kb = Keyboard::default();
        kb.pressed(&ch("a"), Modifiers::default(), KeyDest::Forward(w(1)));
        let first = kb.generation;
        kb.pressed(&ch("a"), Modifiers::default(), KeyDest::Widget(w(2)));
        assert!(kb.generation > first);
        assert_eq!(kb.routes.len(), 1);
        assert_eq!(kb.routes[0].generation, kb.generation);
        assert_eq!(kb.released(&ch("a")), KeyDest::Widget(w(2)));
    }

    #[test]
    fn the_text_slot_holds_one_text_of_a_text_key_and_expires() {
        let mut kb = Keyboard::default();
        kb.pressed(&ch("a"), Modifiers::default(), KeyDest::Forward(w(1)));
        assert_eq!(kb.take_text(), Some(KeyDest::Forward(w(1))));
        assert_eq!(kb.take_text(), None, "một lần nhấn, một chuỗi chữ");
        kb.pressed(
            &Key::Named(NamedKey::Tab),
            Modifiers::default(),
            KeyDest::Navigation,
        );
        assert_eq!(kb.take_text(), None, "phím không sinh chữ không để lại gì");
        kb.pressed(&ch("b"), Modifiers::default(), KeyDest::Widget(w(2)));
        kb.expire_text();
        assert_eq!(kb.take_text(), None, "hết hạn ở sự kiện khác");
    }

    #[test]
    fn a_repeat_uses_the_route_or_nobody_and_arms_its_own_text() {
        let mut kb = Keyboard::default();
        kb.pressed(&ch("a"), Modifiers::default(), KeyDest::Forward(w(1)));
        kb.expire_text();
        let dest = kb.route_of(&ch("a"));
        kb.repeated(&ch("a"), Modifiers::default(), dest);
        assert_eq!(kb.take_text(), Some(KeyDest::Forward(w(1))));
        kb.repeated(&ch("a"), Modifiers::default(), KeyDest::App);
        assert_eq!(kb.take_text(), Some(KeyDest::App), "on_key dùng lần lặp");
        assert_eq!(
            kb.route_of(&ch("z")),
            KeyDest::Nobody,
            "lặp không có lần nhấn"
        );
    }

    #[test]
    fn releasing_a_key_drops_the_text_of_its_press_only() {
        let mut kb = Keyboard::default();
        kb.pressed(&ch("a"), Modifiers::default(), KeyDest::Forward(w(1)));
        kb.pressed(&ch("b"), Modifiers::default(), KeyDest::Forward(w(1)));
        kb.released(&ch("a"));
        assert_eq!(kb.take_text(), Some(KeyDest::Forward(w(1))), "ô là của `b`");
        kb.pressed(&ch("c"), Modifiers::default(), KeyDest::Forward(w(1)));
        kb.released(&ch("c"));
        assert_eq!(kb.take_text(), None);
    }

    #[test]
    fn a_committed_frame_forgets_removed_forward_targets() {
        let mut kb = Keyboard::default();
        kb.pressed(&ch("a"), Modifiers::default(), KeyDest::Forward(w(1)));
        kb.pressed(&ch("b"), Modifiers::default(), KeyDest::Forward(w(2)));
        kb.frame_committed(&[w(2)]);
        assert_eq!(kb.take_text(), Some(KeyDest::Nobody));
        assert_eq!(kb.route_of(&ch("a")), KeyDest::Forward(w(1)));
        assert_eq!(kb.released(&ch("b")), KeyDest::Nobody);
    }

    #[test]
    fn losing_window_focus_clears_routes_text_and_the_pending_focus() {
        let mut kb = Keyboard::default();
        kb.pressed(&ch("a"), Modifiers::default(), KeyDest::Forward(w(1)));
        kb.pending_focus.request(w(3));
        kb.window_focus_lost();
        assert_eq!(kb.route_of(&ch("a")), KeyDest::Nobody);
        assert_eq!(kb.take_text(), None);
        assert_eq!(kb.pending_focus.take(), None);
    }
}
