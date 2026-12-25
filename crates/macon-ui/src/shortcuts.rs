//! Phím tắt (experimental): tổ hợp phím [`KeyChord`], cách đọc/ghi chuỗi như `"Ctrl+Shift+T"`, và bảng
//! ràng buộc [`Shortcuts`] từ tổ hợp phím sang thông điệp của ứng dụng.
//!
//! Module này chỉ là kiểu dữ liệu và hàm thuần: không biết gì về focus hay vòng lặp sự kiện. Nơi gọi (U6)
//! đưa `Key` và `Modifiers` của engine vào [`Shortcuts::lookup`] rồi xử lý thông điệp trả về.
//!
//! Quy ước chung:
//! - Tên phím và tên phím bổ trợ khi đọc **không phân biệt hoa/thường**; khoảng trắng quanh mỗi đoạn
//!   được bỏ qua.
//! - Phím ký tự được lưu bằng chữ thường; so khớp so sánh kết quả `to_lowercase` của hai bên, không phải
//!   case-folding đầy đủ của Unicode (xem [`KeyChord::matches`]).
//! - So khớp phím bổ trợ là **khớp đúng** cả bốn cờ: `Ctrl+T` không khớp khi đang giữ thêm Shift.
//!
//! Lưu ý về Shift và ký tự: với `Ctrl+Shift+1`, winit có thể báo ký tự là `"!"` (ký tự đã đổi theo
//! Shift) thay vì `"1"`, khi đó chord này sẽ không khớp. Điều này **chưa kiểm** trên máy thật; nếu đúng
//! thì cần engine báo phím vật lý (E-KEY). Chord dùng chữ cái (`Ctrl+Shift+T`) không bị ảnh hưởng vì
//! so khớp không phân biệt hoa/thường.

use macon_engine::input::{Key, Modifiers, NamedKey};
use std::fmt;
use std::hash::{Hash, Hasher};

/// Bảng tên chuẩn của phím có tên. Dùng bảng thay vì `match` để thêm biến thể mới ở engine không làm
/// vỡ build; biến thể chưa có trong bảng sẽ không đọc/ghi được bằng chuỗi.
const NAMED_KEYS: &[(NamedKey, &str)] = &[
    (NamedKey::Enter, "Enter"),
    (NamedKey::Escape, "Escape"),
    (NamedKey::Tab, "Tab"),
    (NamedKey::Backspace, "Backspace"),
    (NamedKey::Delete, "Delete"),
    (NamedKey::Space, "Space"),
    (NamedKey::ArrowUp, "ArrowUp"),
    (NamedKey::ArrowDown, "ArrowDown"),
    (NamedKey::ArrowLeft, "ArrowLeft"),
    (NamedKey::ArrowRight, "ArrowRight"),
    (NamedKey::Home, "Home"),
    (NamedKey::End, "End"),
    (NamedKey::PageUp, "PageUp"),
    (NamedKey::PageDown, "PageDown"),
    (NamedKey::F1, "F1"),
    (NamedKey::F2, "F2"),
    (NamedKey::F3, "F3"),
    (NamedKey::F4, "F4"),
    (NamedKey::F5, "F5"),
    (NamedKey::F6, "F6"),
    (NamedKey::F7, "F7"),
    (NamedKey::F8, "F8"),
    (NamedKey::F9, "F9"),
    (NamedKey::F10, "F10"),
    (NamedKey::F11, "F11"),
    (NamedKey::F12, "F12"),
];

/// Tên phụ (alias) khi đọc, chữ thường.
const NAMED_ALIASES: &[(&str, NamedKey)] = &[
    ("return", NamedKey::Enter),
    ("esc", NamedKey::Escape),
    ("del", NamedKey::Delete),
    ("up", NamedKey::ArrowUp),
    ("down", NamedKey::ArrowDown),
    ("left", NamedKey::ArrowLeft),
    ("right", NamedKey::ArrowRight),
    ("pgup", NamedKey::PageUp),
    ("pgdn", NamedKey::PageDown),
];

fn named_label(key: NamedKey) -> String {
    NAMED_KEYS
        .iter()
        .find(|(k, _)| *k == key)
        .map_or_else(|| format!("{key:?}"), |(_, name)| (*name).to_owned())
}

fn named_from_str(token: &str) -> Option<NamedKey> {
    let lower = token.to_lowercase();
    NAMED_KEYS
        .iter()
        .find(|(_, name)| name.to_lowercase() == lower)
        .map(|(k, _)| *k)
        .or_else(|| {
            NAMED_ALIASES
                .iter()
                .find(|(a, _)| *a == lower)
                .map(|(_, k)| *k)
        })
}

/// Experimental: Phím chính của một tổ hợp phím (không gồm phím bổ trợ).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChordKey {
    /// Phím có tên (Enter, PageUp, F6...).
    Named(NamedKey),
    /// Phím sinh ký tự, lưu bằng **chữ thường**.
    Char(String),
}

// `NamedKey` của engine chưa có `Hash`, nên băm theo tên chuẩn (khớp với `PartialEq` vì tên là duy nhất).
impl Hash for ChordKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Self::Named(key) => {
                0u8.hash(state);
                named_label(*key).hash(state);
            }
            Self::Char(text) => {
                1u8.hash(state);
                text.hash(state);
            }
        }
    }
}

/// Experimental: Một tổ hợp phím: phím chính cùng bốn phím bổ trợ.
///
/// Chỉ dựng được bằng [`KeyChord::parse`] (các trường là riêng tư, đọc qua [`KeyChord::key`],
/// [`KeyChord::ctrl`]...), để phím ký tự luôn được lưu bằng chữ thường; dựng tay `Char("T")` sẽ cho một
/// chord không bao giờ khớp.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyChord {
    key: ChordKey,
    ctrl: bool,
    shift: bool,
    alt: bool,
    logo: bool,
}

/// Experimental: Lỗi khi đọc chuỗi tổ hợp phím hoặc khi thêm ràng buộc.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChordParseError {
    /// Chuỗi rỗng, hoặc thiếu phím chính (ví dụ `"Ctrl+"`).
    Empty,
    /// Tên phím hoặc phím bổ trợ không nhận ra (chứa đoạn gây lỗi).
    UnknownKey(String),
    /// Có đoạn rỗng giữa các dấu `+` (ví dụ `"+T"`, `"++"`, `"Ctrl++T"`, `"+++"`).
    EmptySegment,
    /// Phím bổ trợ viết lặp, kể cả khi khác cách viết (ví dụ `"Ctrl+Control+T"`); chứa đoạn bị lặp.
    DuplicateModifier(String),
    /// Tổ hợp phím đã được ràng buộc (chứa nhãn chuẩn của tổ hợp). Chỉ do [`Shortcuts::bind`] báo.
    Duplicate(String),
}

impl fmt::Display for ChordParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("the key chord is empty or has no main key"),
            Self::UnknownKey(token) => write!(f, "unknown key or modifier {token:?}"),
            Self::EmptySegment => {
                f.write_str("the key chord has an empty segment between '+' signs")
            }
            Self::DuplicateModifier(token) => {
                write!(f, "modifier {token:?} is repeated in the key chord")
            }
            Self::Duplicate(label) => write!(f, "key chord {label} is already bound"),
        }
    }
}

impl std::error::Error for ChordParseError {}

impl KeyChord {
    /// Experimental: Phím chính.
    pub fn key(&self) -> &ChordKey {
        &self.key
    }

    /// Experimental: Cần giữ Ctrl?
    pub fn ctrl(&self) -> bool {
        self.ctrl
    }

    /// Experimental: Cần giữ Shift?
    pub fn shift(&self) -> bool {
        self.shift
    }

    /// Experimental: Cần giữ Alt?
    pub fn alt(&self) -> bool {
        self.alt
    }

    /// Experimental: Cần giữ phím logo (Windows/Command)?
    pub fn logo(&self) -> bool {
        self.logo
    }

    /// Experimental: Đọc chuỗi như `"Ctrl+Shift+T"`, `"Ctrl+="`, `"Shift+PageUp"`, `"Ctrl+Shift+F6"`.
    ///
    /// Các đoạn nối bằng `+`; đoạn cuối là phím chính, các đoạn trước là phím bổ trợ (`Ctrl`/`Control`,
    /// `Shift`, `Alt`/`Option`, `Logo`/`Super`/`Win`/`Meta`/`Cmd`/`Command`). Phím chính là tên phím
    /// (`Enter`, `Esc`, `Space`, `ArrowUp`, `PageUp`, `F1`..`F12`...) hoặc đúng một ký tự. Hiện chỉ có
    /// `F1`..`F12`; `F13`..`F24` chưa đọc được cho tới khi nâng phiên bản engine (sẽ làm ở thay đổi riêng). Dấu `+` làm
    /// phím chính viết là `"Ctrl++"` hoặc `"+"`. Không phân biệt hoa/thường.
    ///
    /// Ký tự mà chữ thường của nó dài hơn một ký tự (như `İ`, thành `i` kèm dấu chấm) bị từ chối để
    /// [`KeyChord::label`] luôn khứ hồi đúng.
    ///
    /// # Errors
    /// [`ChordParseError::Empty`] khi chuỗi rỗng hoặc thiếu phím chính;
    /// [`ChordParseError::EmptySegment`] khi có đoạn rỗng giữa các dấu `+` (`"+T"`, `"Ctrl++T"`);
    /// [`ChordParseError::DuplicateModifier`] khi phím bổ trợ lặp (`"Ctrl+Control+T"`);
    /// [`ChordParseError::UnknownKey`] khi tên phím lạ, ký tự điều khiển, hoặc phím bổ trợ sai tên.
    pub fn parse(s: &str) -> Result<Self, ChordParseError> {
        let s = s.trim();
        if s.is_empty() {
            return Err(ChordParseError::Empty);
        }
        // Tách phần phím bổ trợ khỏi phím chính. Phím chính `+` có dạng `+` hoặc `...++`.
        let (mods_part, key_token) = if s == "+" {
            (None, "+")
        } else if let Some(head) = s.strip_suffix("++") {
            (Some(head), "+")
        } else if let Some((head, last)) = s.rsplit_once('+') {
            (Some(head), last.trim())
        } else {
            (None, s)
        };
        if key_token.is_empty() {
            return Err(ChordParseError::Empty);
        }

        let mut chord = Self {
            key: Self::parse_key(key_token)?,
            ctrl: false,
            shift: false,
            alt: false,
            logo: false,
        };
        // `mods_part` có mặt nghĩa là trước phím chính có dấu `+`: phải có ít nhất một phím bổ trợ, và
        // mỗi đoạn không được rỗng (chặn `+T`, `++`, `Ctrl++T`, `+++`).
        if let Some(mods_part) = mods_part {
            for token in mods_part.split('+') {
                let token = token.trim();
                if token.is_empty() {
                    return Err(ChordParseError::EmptySegment);
                }
                let slot = match token.to_lowercase().as_str() {
                    "ctrl" | "control" => &mut chord.ctrl,
                    "shift" => &mut chord.shift,
                    "alt" | "option" => &mut chord.alt,
                    "logo" | "super" | "win" | "meta" | "cmd" | "command" => &mut chord.logo,
                    _ => return Err(ChordParseError::UnknownKey(token.to_owned())),
                };
                if *slot {
                    return Err(ChordParseError::DuplicateModifier(token.to_owned()));
                }
                *slot = true;
            }
        }
        Ok(chord)
    }

    fn parse_key(token: &str) -> Result<ChordKey, ChordParseError> {
        if let Some(named) = named_from_str(token) {
            return Ok(ChordKey::Named(named));
        }
        let mut chars = token.chars();
        match (chars.next(), chars.next()) {
            // Ký tự có chữ thường dài hơn một ký tự (như `İ` thành `i` + dấu chấm) bị từ chối để nhãn
            // `label()` luôn đọc lại được bằng `parse`.
            (Some(c), None) if !c.is_control() && c.to_lowercase().count() == 1 => {
                Ok(ChordKey::Char(c.to_lowercase().collect()))
            }
            _ => Err(ChordParseError::UnknownKey(token.to_owned())),
        }
    }

    /// Experimental: Tổ hợp này có khớp phím và phím bổ trợ vừa nhận không?
    ///
    /// Khớp đúng cả bốn cờ phím bổ trợ. Ký tự được so sau khi đổi sang chữ thường bằng `to_lowercase`
    /// của thư viện chuẩn, nên `Ctrl+Shift+T` khớp cả `Key::Character("T")` lẫn `"t"`. Đây không phải
    /// case-folding đầy đủ của Unicode: hai ký tự có cùng chữ hoa nhưng chữ thường khác nhau vẫn là hai
    /// phím khác nhau. Ví dụ `Ctrl+ς` (sigma cuối từ) chỉ khớp `"ς"`, còn `Ctrl+σ` và `Ctrl+Σ` khớp cả
    /// `"σ"` lẫn `"Σ"`; tương tự `ı`, `ſ`, `µ` không khớp `i`, `s`, `μ`. `Key::Unidentified` không bao
    /// giờ khớp.
    pub fn matches(&self, key: &Key, modifiers: Modifiers) -> bool {
        if self.ctrl != modifiers.ctrl
            || self.shift != modifiers.shift
            || self.alt != modifiers.alt
            || self.logo != modifiers.logo
        {
            return false;
        }
        match (&self.key, key) {
            (ChordKey::Named(want), Key::Named(got)) => want == got,
            (ChordKey::Char(want), Key::Character(got)) => *want == got.to_lowercase(),
            _ => false,
        }
    }

    /// Experimental: Nhãn chuẩn để hiện ra (ví dụ trong bảng lệnh), như `"Ctrl+Shift+T"`.
    ///
    /// Thứ tự phím bổ trợ cố định: Ctrl, Shift, Alt, Logo. Ký tự viết hoa khi chữ hoa là đúng một ký tự
    /// và đổi lại đúng ký tự gốc (`ı`, `ſ`, `µ` giữ nguyên chữ thường). Nhãn đọc lại bằng
    /// [`KeyChord::parse`] ra đúng tổ hợp ban đầu.
    pub fn label(&self) -> String {
        let mut out = String::new();
        for (on, name) in [
            (self.ctrl, "Ctrl"),
            (self.shift, "Shift"),
            (self.alt, "Alt"),
            (self.logo, "Logo"),
        ] {
            if on {
                out.push_str(name);
                out.push('+');
            }
        }
        match &self.key {
            ChordKey::Named(key) => out.push_str(&named_label(*key)),
            ChordKey::Char(text) => {
                // Chỉ viết hoa khi chữ hoa là một ký tự và đổi lại đúng về `text` (loại `ı`, `ſ`, `µ`...
                // vì chữ hoa của chúng đọc lại ra ký tự thường khác); còn lại giữ nguyên để khứ hồi đúng.
                let mut upper = text.chars().flat_map(char::to_uppercase);
                match (upper.next(), upper.next()) {
                    (Some(c), None) if c.to_lowercase().eq(text.chars()) => out.push(c),
                    _ => out.push_str(text),
                }
            }
        }
        out
    }
}

/// Experimental: Bảng ràng buộc tổ hợp phím → thông điệp, theo thứ tự thêm vào.
///
/// Mỗi tổ hợp phím chỉ được ràng buộc một lần ([`ChordParseError::Duplicate`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Shortcuts<Msg> {
    bindings: Vec<(KeyChord, Msg)>,
}

impl<Msg> Default for Shortcuts<Msg> {
    fn default() -> Self {
        Self {
            bindings: Vec::new(),
        }
    }
}

impl<Msg> Shortcuts<Msg> {
    /// Experimental: Bảng rỗng.
    pub fn new() -> Self {
        Self::default()
    }

    /// Experimental: Thêm một ràng buộc từ chuỗi tổ hợp phím (xem [`KeyChord::parse`]).
    ///
    /// # Errors
    /// Lỗi đọc chuỗi, hoặc [`ChordParseError::Duplicate`] nếu tổ hợp đã có trong bảng.
    ///
    /// Hàm nhận bảng theo giá trị (kiểu xây dựng nối tiếp): khi lỗi, bảng đang xây bị bỏ cùng thông điệp
    /// vừa thêm. Gặp lỗi thì coi cấu hình phím là sai và dừng, hoặc dựng lại bảng từ đầu.
    pub fn bind(mut self, chord: &str, msg: Msg) -> Result<Self, ChordParseError> {
        let chord = KeyChord::parse(chord)?;
        if self.bindings.iter().any(|(existing, _)| *existing == chord) {
            return Err(ChordParseError::Duplicate(chord.label()));
        }
        self.bindings.push((chord, msg));
        Ok(self)
    }

    /// Experimental: Duyệt các ràng buộc theo thứ tự thêm vào (để hiện trong bảng lệnh).
    pub fn iter(&self) -> impl Iterator<Item = (&KeyChord, &Msg)> {
        self.bindings.iter().map(|(chord, msg)| (chord, msg))
    }

    /// Experimental: Số ràng buộc.
    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    /// Experimental: Bảng không có ràng buộc nào?
    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }
}

impl<Msg: Clone> Shortcuts<Msg> {
    /// Experimental: Thông điệp của tổ hợp khớp phím vừa nhận, nếu có.
    pub fn lookup(&self, key: &Key, modifiers: Modifiers) -> Option<Msg> {
        self.bindings
            .iter()
            .find(|(chord, _)| chord.matches(key, modifiers))
            .map(|(_, msg)| msg.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    // Không dựng `Modifiers` bằng literal (struct có thể mở rộng ở engine).
    #[allow(clippy::field_reassign_with_default)]
    fn mods(ctrl: bool, shift: bool, alt: bool, logo: bool) -> Modifiers {
        let mut m = Modifiers::default();
        m.ctrl = ctrl;
        m.shift = shift;
        m.alt = alt;
        m.logo = logo;
        m
    }

    fn ch(s: &str) -> Key {
        Key::Character(s.to_owned())
    }

    fn chord(s: &str) -> KeyChord {
        KeyChord::parse(s).unwrap_or_else(|e| panic!("parse {s:?}: {e}"))
    }

    #[test]
    fn parse_ctrl_shift_t() {
        let c = chord("Ctrl+Shift+T");
        assert_eq!(c.key, ChordKey::Char("t".into()));
        assert!(c.ctrl && c.shift && !c.alt && !c.logo);
    }

    #[test]
    fn label_round_trips_for_representative_chords() {
        for s in [
            "Ctrl+Shift+T",
            "Ctrl+=",
            "Ctrl++",
            "+",
            "Shift+PageUp",
            "Ctrl+Shift+F6",
            "Ctrl+Alt+Delete",
            "Logo+Space",
            "Ctrl+Shift+Alt+Logo+ArrowLeft",
            "Escape",
            "Ctrl+1",
            "Ctrl+,",
        ] {
            let parsed = chord(s);
            assert_eq!(parsed.label(), s, "nhãn chuẩn của {s:?}");
            assert_eq!(chord(&parsed.label()), parsed, "khứ hồi {s:?}");
        }
    }

    #[test]
    fn label_normalizes_spelling_and_order() {
        assert_eq!(chord("shift + ctrl + t").label(), "Ctrl+Shift+T");
        assert_eq!(chord("CONTROL+esc").label(), "Ctrl+Escape");
        assert_eq!(chord("cmd+option+pgup").label(), "Alt+Logo+PageUp");
    }

    #[test]
    fn ctrl_shift_t_matches_upper_and_lower_case() {
        let c = chord("Ctrl+Shift+T");
        let m = mods(true, true, false, false);
        assert!(c.matches(&ch("T"), m));
        assert!(c.matches(&ch("t"), m));
        assert!(!c.matches(&ch("y"), m));
    }

    #[test]
    fn modifiers_must_match_exactly() {
        let c = chord("Ctrl+T");
        assert!(c.matches(&ch("t"), mods(true, false, false, false)));
        assert!(!c.matches(&ch("t"), mods(true, true, false, false)));
        assert!(!c.matches(&ch("t"), mods(true, false, true, false)));
        assert!(!c.matches(&ch("t"), mods(true, false, false, true)));
        assert!(!c.matches(&ch("t"), mods(false, false, false, false)));
    }

    #[test]
    fn chord_without_modifiers_rejects_held_modifiers() {
        let c = chord("Escape");
        assert!(c.matches(&Key::Named(NamedKey::Escape), Modifiers::default()));
        assert!(!c.matches(
            &Key::Named(NamedKey::Escape),
            mods(false, true, false, false)
        ));
    }

    #[test]
    fn ctrl_equals_matches_equals_only() {
        let c = chord("Ctrl+=");
        let m = mods(true, false, false, false);
        assert!(c.matches(&ch("="), m));
        assert!(!c.matches(&ch("-"), m));
        // Ctrl+Shift+= thường ra "+": chord khác, không khớp chord Ctrl+=.
        assert!(!c.matches(&ch("+"), mods(true, true, false, false)));
    }

    #[test]
    fn plus_key_is_parseable() {
        let c = chord("Ctrl++");
        assert_eq!(c.key, ChordKey::Char("+".into()));
        assert!(c.ctrl && !c.shift);
        assert_eq!(chord("+").key, ChordKey::Char("+".into()));
        assert_eq!(chord("Ctrl+Shift++").key, ChordKey::Char("+".into()));
    }

    #[test]
    fn function_keys_f1_to_f12_parse_and_match() {
        let table = [
            NamedKey::F1,
            NamedKey::F2,
            NamedKey::F3,
            NamedKey::F4,
            NamedKey::F5,
            NamedKey::F6,
            NamedKey::F7,
            NamedKey::F8,
            NamedKey::F9,
            NamedKey::F10,
            NamedKey::F11,
            NamedKey::F12,
        ];
        for (i, named) in table.into_iter().enumerate() {
            let text = format!("F{}", i + 1);
            let c = chord(&text);
            assert_eq!(c.key, ChordKey::Named(named));
            assert!(c.matches(&Key::Named(named), Modifiers::default()));
            assert_eq!(c.label(), text);
            // Có thể viết thường.
            assert_eq!(chord(&text.to_lowercase()), c);
        }
    }

    #[test]
    fn f13_is_unknown() {
        assert_eq!(
            KeyChord::parse("F13"),
            Err(ChordParseError::UnknownKey("F13".into()))
        );
    }

    #[test]
    fn ctrl_shift_f6_matches_default_focus_escape() {
        let c = chord("Ctrl+Shift+F6");
        assert!(c.matches(&Key::Named(NamedKey::F6), mods(true, true, false, false)));
        assert!(!c.matches(&Key::Named(NamedKey::F6), mods(true, false, false, false)));
        assert!(!c.matches(&Key::Named(NamedKey::F5), mods(true, true, false, false)));
    }

    #[test]
    fn named_keys_and_aliases_parse() {
        assert_eq!(chord("Shift+PageUp").key, ChordKey::Named(NamedKey::PageUp));
        assert_eq!(chord("Shift+pgup").key, ChordKey::Named(NamedKey::PageUp));
        assert_eq!(chord("Return").key, ChordKey::Named(NamedKey::Enter));
        assert_eq!(chord("Esc").key, ChordKey::Named(NamedKey::Escape));
        assert_eq!(chord("Up").key, ChordKey::Named(NamedKey::ArrowUp));
        assert_eq!(chord("space").key, ChordKey::Named(NamedKey::Space));
        assert_eq!(chord("Ctrl+Tab").key, ChordKey::Named(NamedKey::Tab));
    }

    #[test]
    fn every_named_key_round_trips() {
        for (named, name) in NAMED_KEYS {
            let c = chord(name);
            assert_eq!(c.key, ChordKey::Named(*named));
            assert_eq!(c.label(), *name);
        }
    }

    #[test]
    fn modifier_aliases_parse() {
        let c = chord("Control+Option+Super+Shift+x");
        assert!(c.ctrl && c.alt && c.logo && c.shift);
        for alias in ["Logo", "Super", "Win", "Meta", "Cmd", "Command"] {
            assert!(chord(&format!("{alias}+x")).logo, "{alias}");
        }
    }

    #[test]
    fn empty_and_missing_key_are_errors() {
        assert_eq!(KeyChord::parse(""), Err(ChordParseError::Empty));
        assert_eq!(KeyChord::parse("   "), Err(ChordParseError::Empty));
        assert_eq!(KeyChord::parse("Ctrl+"), Err(ChordParseError::Empty));
        assert_eq!(KeyChord::parse("Ctrl+ "), Err(ChordParseError::Empty));
    }

    #[test]
    fn unknown_names_are_errors() {
        assert_eq!(
            KeyChord::parse("Ctrl+Foo"),
            Err(ChordParseError::UnknownKey("Foo".into()))
        );
        assert_eq!(
            KeyChord::parse("Hyper+T"),
            Err(ChordParseError::UnknownKey("Hyper".into()))
        );
        assert_eq!(
            KeyChord::parse("Ctrl+Shift"),
            Err(ChordParseError::UnknownKey("Shift".into()))
        );
    }

    #[test]
    fn repeated_modifier_is_error() {
        assert_eq!(
            KeyChord::parse("Ctrl+Control+T"),
            Err(ChordParseError::DuplicateModifier("Control".into()))
        );
        assert_eq!(
            KeyChord::parse("Ctrl+Ctrl+T"),
            Err(ChordParseError::DuplicateModifier("Ctrl".into()))
        );
        assert_eq!(
            KeyChord::parse("Shift+Ctrl+shift+T"),
            Err(ChordParseError::DuplicateModifier("shift".into()))
        );
    }

    #[test]
    fn stray_separators_are_errors() {
        // Dấu phân cách thừa không được nuốt thành chord hợp lệ.
        for s in ["+T", "++", "Ctrl++T", "+++", "Ctrl+++", "+ +T", "Ctrl+ +T"] {
            assert_eq!(
                KeyChord::parse(s),
                Err(ChordParseError::EmptySegment),
                "{s:?}"
            );
        }
        assert_eq!(KeyChord::parse("Ctrl+"), Err(ChordParseError::Empty));
        assert_eq!(KeyChord::parse("+Ctrl+"), Err(ChordParseError::Empty));
        // Dạng hợp lệ có dấu `+` làm phím chính vẫn đọc được.
        assert_eq!(chord("+").key, ChordKey::Char("+".into()));
        assert!(chord("Ctrl++").ctrl);
    }

    #[test]
    fn control_character_key_is_error() {
        assert!(matches!(
            KeyChord::parse("Ctrl+\u{1}"),
            Err(ChordParseError::UnknownKey(_))
        ));
    }

    #[test]
    fn unidentified_matches_nothing() {
        let all = [chord("Ctrl+T"), chord("Escape"), chord("F6"), chord("+")];
        for c in all {
            for m in [
                Modifiers::default(),
                mods(true, true, true, true),
                mods(true, false, false, false),
            ] {
                assert!(!c.matches(&Key::Unidentified, m), "{c:?}");
            }
        }
    }

    #[test]
    fn named_and_character_do_not_cross_match() {
        assert!(!chord("Ctrl+Space").matches(&ch(" "), mods(true, false, false, false)));
        assert!(!chord("Ctrl+a").matches(
            &Key::Named(NamedKey::Enter),
            mods(true, false, false, false)
        ));
    }

    #[test]
    fn non_ascii_characters_compare_case_insensitively() {
        let c = chord("Ctrl+É");
        assert_eq!(c.key, ChordKey::Char("é".into()));
        let m = mods(true, false, false, false);
        assert!(c.matches(&ch("é"), m));
        assert!(c.matches(&ch("É"), m));
        assert_eq!(c.label(), "Ctrl+É");
    }

    #[test]
    fn matching_compares_to_lowercase_not_full_case_folding() {
        let m = mods(true, false, false, false);
        // `Σ` (U+03A3) và `σ` (U+03C3) cùng một phím: `Σ` đứng riêng có chữ thường là `σ`.
        for s in ["Ctrl+Σ", "Ctrl+σ"] {
            let c = chord(s);
            assert_eq!(c.key, ChordKey::Char("σ".into()), "{s}");
            assert!(c.matches(&ch("Σ"), m), "{s} khớp Σ");
            assert!(c.matches(&ch("σ"), m), "{s} khớp σ");
            assert!(!c.matches(&ch("ς"), m), "{s} không khớp ς");
        }
        // `ς` (U+03C2, sigma cuối từ) là một phím riêng: `to_lowercase` của nó vẫn là `ς`, nên không
        // khớp `Σ`/`σ`. Đây là ngoại lệ đã ghi trong tài liệu của `KeyChord::matches`.
        let fin = chord("Ctrl+ς");
        assert_eq!(fin.key, ChordKey::Char("ς".into()));
        assert!(fin.matches(&ch("ς"), m));
        assert!(!fin.matches(&ch("Σ"), m));
        assert!(!fin.matches(&ch("σ"), m));
        assert_ne!(fin, chord("Ctrl+σ"));
        assert_eq!(fin.label(), "Ctrl+ς");
        assert_eq!(chord("Ctrl+Σ").label(), "Ctrl+Σ");
        // Các ký tự khác mà case-folding đầy đủ sẽ gập, nhưng `to_lowercase` thì không.
        assert!(!chord("Ctrl+s").matches(&ch("ſ"), m));
        assert!(!chord("Ctrl+μ").matches(&ch("µ"), m));
    }

    #[test]
    fn label_round_trips_for_non_ascii_characters() {
        for s in [
            "Ctrl+É",
            "Ctrl+é",
            "Ctrl+ß",
            "Ctrl+ı",
            "Ctrl+ſ",
            "Ctrl+µ",
            "Ctrl+ω",
            "Ctrl+Ω",
            "Ctrl+\u{2126}",
            "Ctrl+я",
            "Alt+ñ",
            "Ctrl+Σ",
            "Ctrl+ς",
            "Ctrl+Ǆ",
            "Ctrl+ǅ",
            "Ctrl+中",
        ] {
            let parsed = chord(s);
            assert_eq!(chord(&parsed.label()), parsed, "khứ hồi {s:?}");
        }
        // Nhãn của ký tự có chữ hoa không đổi lại được giữ ở dạng chữ thường.
        assert_eq!(chord("Ctrl+ı").label(), "Ctrl+ı");
        assert_eq!(chord("Ctrl+µ").label(), "Ctrl+µ");
    }

    #[test]
    fn character_with_multi_char_lowercase_is_rejected() {
        // `İ` (U+0130) có chữ thường là `i` + U+0307: không khứ hồi được nên bị từ chối khi đọc.
        assert_eq!(
            KeyChord::parse("Ctrl+\u{130}"),
            Err(ChordParseError::UnknownKey("\u{130}".into()))
        );
        assert!(KeyChord::parse("Ctrl+i\u{307}").is_err());
    }

    #[test]
    fn chord_is_hashable_and_distinct() {
        let mut set = HashSet::new();
        for s in [
            "Ctrl+T",
            "ctrl+t",
            "Ctrl+Shift+T",
            "F6",
            "Ctrl+F6",
            "Ctrl+Y",
            "Esc",
            "Escape",
            "Return",
            "Enter",
        ] {
            set.insert(chord(s));
        }
        assert_eq!(
            set.len(),
            7,
            "Ctrl+T/ctrl+t, Esc/Escape và Return/Enter là cùng một chord"
        );
    }

    #[test]
    fn shortcuts_lookup_finds_bound_message() {
        let s = Shortcuts::new()
            .bind("Ctrl+Shift+T", "new-tab")
            .and_then(|s| s.bind("Ctrl+=", "zoom-in"))
            .and_then(|s| s.bind("Ctrl+Shift+F6", "leave-focus"))
            .expect("bind");
        let c = mods(true, false, false, false);
        let cs = mods(true, true, false, false);
        assert_eq!(s.lookup(&ch("T"), cs), Some("new-tab"));
        assert_eq!(s.lookup(&ch("t"), cs), Some("new-tab"));
        assert_eq!(s.lookup(&ch("="), c), Some("zoom-in"));
        assert_eq!(s.lookup(&Key::Named(NamedKey::F6), cs), Some("leave-focus"));
        assert_eq!(s.lookup(&ch("t"), c), None);
        assert_eq!(s.lookup(&Key::Unidentified, cs), None);
        assert_eq!(s.len(), 3);
        assert!(!s.is_empty());
    }

    #[test]
    fn shortcuts_duplicate_bind_is_error_even_with_different_spelling() {
        let first = Shortcuts::new().bind("Ctrl+T", 1).expect("bind");
        assert_eq!(
            first.clone().bind("ctrl+t", 2),
            Err(ChordParseError::Duplicate("Ctrl+T".into()))
        );
        assert_eq!(
            first.clone().bind("Control+T", 2),
            Err(ChordParseError::Duplicate("Ctrl+T".into()))
        );
        // Khác phím bổ trợ thì không trùng.
        assert!(first.bind("Ctrl+Shift+T", 2).is_ok());
    }

    #[test]
    fn shortcuts_bind_propagates_parse_errors() {
        assert_eq!(
            Shortcuts::<u8>::new().bind("", 1),
            Err(ChordParseError::Empty)
        );
        assert_eq!(
            Shortcuts::<u8>::new().bind("Ctrl+Foo", 1),
            Err(ChordParseError::UnknownKey("Foo".into()))
        );
    }

    #[test]
    fn shortcuts_iter_keeps_insertion_order_and_labels() {
        let s = Shortcuts::new()
            .bind("F6", 'a')
            .and_then(|s| s.bind("Ctrl+Shift+T", 'b'))
            .and_then(|s| s.bind("Shift+PageUp", 'c'))
            .expect("bind");
        let items: Vec<(String, char)> = s.iter().map(|(c, m)| (c.label(), *m)).collect();
        assert_eq!(
            items,
            vec![
                ("F6".to_owned(), 'a'),
                ("Ctrl+Shift+T".to_owned(), 'b'),
                ("Shift+PageUp".to_owned(), 'c'),
            ]
        );
    }

    #[test]
    fn shortcuts_without_lookup_do_not_need_clone_msg() {
        struct NoClone(u8);
        let s = Shortcuts::new()
            .bind("Ctrl+T", NoClone(1))
            .and_then(|s| s.bind("F6", NoClone(2)))
            .expect("bind");
        assert_eq!(s.len(), 2);
        assert!(!s.is_empty());
        let ids: Vec<u8> = s.iter().map(|(_, m)| m.0).collect();
        assert_eq!(ids, vec![1, 2]);
    }

    #[test]
    fn shortcuts_default_is_empty_and_needs_no_default_msg() {
        #[derive(Clone, PartialEq, Debug)]
        struct NoDefault;
        let s: Shortcuts<NoDefault> = Shortcuts::default();
        assert!(s.is_empty());
        assert_eq!(s.lookup(&ch("a"), Modifiers::default()), None);
    }

    #[test]
    fn error_display_is_vietnamese_and_mentions_token() {
        assert!(
            ChordParseError::UnknownKey("Foo".into())
                .to_string()
                .contains("Foo")
        );
        assert!(
            ChordParseError::Duplicate("Ctrl+T".into())
                .to_string()
                .contains("Ctrl+T")
        );
        assert!(!ChordParseError::Empty.to_string().is_empty());
        assert!(!ChordParseError::EmptySegment.to_string().is_empty());
        let dup = ChordParseError::DuplicateModifier("Ctrl".into()).to_string();
        assert!(dup.contains("Ctrl") && dup.contains("repeated"));
    }
}
