//! Lõi soạn văn bản thuần (U8a): trạng thái, lệnh và phép biến đổi, không phụ thuộc layout, font hay GPU.
//!
//! [`TextEditState`] giữ chuỗi, vị trí con trỏ, điểm neo vùng chọn và văn bản đang soạn của IME (preedit).
//! Mọi vị trí là **chỉ số byte UTF-8 nằm trên ranh giới grapheme** (UAX #29), cùng quy ước với
//! [`macon_engine::text_index`]. Nhờ vậy một cụm như `e` + dấu tổ hợp, `👩‍💻` hay `🇻🇳` luôn được xử lý như một đơn vị.
//!
//! Hai việc nằm ngoài lõi này (thuộc widget `TextInput`, U8b): đo vị trí caret trên màn hình và nối với sự kiện nền tảng.
//! Lõi này chỉ nhận [`EditCommand`] và báo [`EditOutcome`]; [`command_for_key`] đổi phím sang lệnh theo quy ước Windows.
//!
//! Quy ước chung:
//! - Đây là lõi **một dòng**: mọi ký tự điều khiển (nhóm Cc: xuống dòng, tab, NEL U+0085, …) và mọi ngắt bắt buộc
//!   của UAX #14 (thêm U+2028, U+2029) bị **loại** ở mọi đường vào (chèn, giá trị của app, preedit), theo **một** quy
//!   tắc (`single_line_text`).
//! - Preedit do IME sở hữu. Chỉ [`EditCommand::SetPreedit`] và [`EditCommand::Insert`] tác động lên nó theo cách riêng;
//!   mọi lệnh khác **huỷ preedit trước** rồi mới chạy, để trạng thái không bao giờ kẹt nếu IME quên báo kết thúc.
//! - Soạn bằng IME không làm mất chữ đang chọn: chuỗi chính và vùng chọn **giữ nguyên suốt phiên soạn**, preedit chỉ
//!   che vùng chọn khi hiển thị. Chỉ [`EditCommand::Insert`] (IME chốt) mới thay vùng chọn. Huỷ thuần tuý
//!   ([`EditCommand::ClearPreedit`], `SetPreedit` rỗng) để lại chuỗi và vùng chọn như trước khi soạn. Lệnh khác thì
//!   huỷ preedit **rồi thực thi** trên trạng thái đã khôi phục đó: `Move` có thể đổi hoặc thu vùng chọn, `Backspace`
//!   và `Delete` xoá vùng chọn (chữ vẫn nằm trong chuỗi chính suốt phiên soạn).
//! - Đầu vào sai không gây panic: vị trí ngoài chuỗi hoặc nằm giữa grapheme được kẹp về ranh giới gần nhất phía trước.

use std::borrow::Cow;
use std::ops::Range;

use macon_engine::input::{Key, Modifiers, NamedKey};
use macon_engine::text_index::{self, Direction};

/// Experimental: văn bản đang được IME soạn, chưa chốt vào chuỗi chính.
///
/// `cursor` là khoảng `(đầu, cuối)` theo byte trong `text` mà IME muốn tô đậm hoặc đặt con trỏ; `None` nghĩa là IME
/// ẩn con trỏ. Khoảng không hợp lệ (ngoài chuỗi, đảo ngược, hoặc giữa một ký tự) bị bỏ thành `None` khi áp dụng.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Preedit {
    /// Experimental: chữ đang soạn (không rỗng khi đã được áp dụng).
    pub text: String,
    /// Experimental: khoảng con trỏ/tô đậm của IME, tính bằng byte trong `text`.
    pub cursor: Option<(usize, usize)>,
}

impl Preedit {
    /// Experimental: dựng preedit từ chữ và khoảng con trỏ của IME.
    pub fn new(text: impl Into<String>, cursor: Option<(usize, usize)>) -> Self {
        Self {
            text: text.into(),
            cursor,
        }
    }

    /// Chỉ giữ `cursor` nếu nó là khoảng hợp lệ trên ranh giới ký tự của `text`.
    fn normalized(mut self) -> Self {
        let valid = self.cursor.is_some_and(|(start, end)| {
            start <= end
                && text_index::check_char_boundary(&self.text, start).is_ok()
                && text_index::check_char_boundary(&self.text, end).is_ok()
        });
        if !valid {
            self.cursor = None;
        }
        self
    }
}

/// Experimental: hướng di chuyển con trỏ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Motion {
    /// Experimental: lùi một grapheme.
    Left,
    /// Experimental: tiến một grapheme.
    Right,
    /// Experimental: về đầu từ hiện tại hoặc từ liền trước (quy ước Windows: bỏ qua khoảng trắng).
    WordLeft,
    /// Experimental: tới đầu từ kế tiếp (quy ước Windows: bỏ qua khoảng trắng sau từ hiện tại).
    WordRight,
    /// Experimental: về đầu chuỗi (lõi một dòng).
    Home,
    /// Experimental: tới cuối chuỗi (lõi một dòng).
    End,
}

/// Experimental: một lệnh soạn thảo áp lên [`TextEditState`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditCommand {
    /// Experimental: chèn chữ tại con trỏ, thay vùng chọn nếu có; cũng là cách chốt preedit của IME.
    ///
    /// Con trỏ nằm ngay sau phần vừa chèn. Nếu phần chèn ghép với chữ phía sau thành một grapheme (ví dụ chèn
    /// `e` trước dấu tổ hợp U+0301), con trỏ nằm sau grapheme đã ghép đó.
    Insert(String),
    /// Experimental: xoá vùng chọn, nếu không có thì xoá grapheme liền trước con trỏ.
    Backspace,
    /// Experimental: xoá vùng chọn, nếu không có thì xoá grapheme liền sau con trỏ.
    Delete,
    /// Experimental: xoá vùng chọn, nếu không có thì xoá tới đầu từ phía trước (Ctrl+Backspace).
    DeleteWordBackward,
    /// Experimental: xoá vùng chọn, nếu không có thì xoá tới đầu từ kế tiếp (Ctrl+Delete).
    DeleteWordForward,
    /// Experimental: di chuyển con trỏ; `select` giữ điểm neo để mở rộng vùng chọn (Shift).
    Move {
        /// Experimental: hướng di chuyển.
        motion: Motion,
        /// Experimental: `true` thì giữ điểm neo (mở rộng vùng chọn), `false` thì thu vùng chọn về con trỏ.
        select: bool,
    },
    /// Experimental: chọn toàn bộ chuỗi.
    SelectAll,
    /// Experimental: đặt con trỏ tại byte đã cho (ví dụ từ hit-test chuột); `select` giữ điểm neo (kéo chuột, Shift+nhấp).
    SetCaret {
        /// Experimental: chỉ số byte; được kẹp về ranh giới grapheme gần nhất phía trước.
        byte: usize,
        /// Experimental: `true` thì giữ điểm neo.
        select: bool,
    },
    /// Experimental: IME báo preedit mới. Chữ rỗng tương đương [`EditCommand::ClearPreedit`].
    ///
    /// Không sửa chuỗi chính, con trỏ hay vùng chọn: nếu đang chọn chữ thì preedit chỉ che vùng chọn khi hiển thị
    /// ([`TextEditState::display`]) và chữ đó chỉ bị thay khi IME chốt bằng [`EditCommand::Insert`].
    SetPreedit(Preedit),
    /// Experimental: huỷ preedit mà không chèn gì (IME kết thúc hoặc bị huỷ). Chuỗi chính và vùng chọn trước khi soạn
    /// còn nguyên.
    ClearPreedit,
}

/// Experimental: kết quả của một lệnh, để widget biết cần phát sự kiện nào và vẽ lại gì.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct EditOutcome {
    /// Experimental: chuỗi chính đã đổi (cần báo `on_change` cho app).
    pub text_changed: bool,
    /// Experimental: vị trí con trỏ hoặc điểm neo đã đổi (so theo giá trị byte, nên xoá phía sau con trỏ không tính).
    pub caret_moved: bool,
    /// Experimental: preedit đã đổi (xuất hiện, đổi nội dung/khoảng con trỏ, hoặc biến mất).
    pub preedit_changed: bool,
}

/// Experimental: trạng thái soạn văn bản một dòng. Xem tài liệu module về quy ước chỉ số và preedit.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TextEditState {
    text: String,
    /// Vị trí con trỏ (byte, ranh giới grapheme của `text`).
    caret: usize,
    /// Điểm neo vùng chọn; bằng `caret` khi không có vùng chọn.
    anchor: usize,
    preedit: Option<Preedit>,
    /// Số grapheme tối đa của `text`.
    max_len: Option<usize>,
}

impl TextEditState {
    /// Experimental: trạng thái với chữ ban đầu (loại ký tự điều khiển và ngắt dòng, quy tắc một dòng của module), con trỏ ở
    /// cuối, không có vùng chọn.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let text = normalized(&text, None).into_owned();
        let end = text.len();
        Self {
            text,
            caret: end,
            anchor: end,
            preedit: None,
            max_len: None,
        }
    }

    /// Experimental: đặt giới hạn số **grapheme** của chuỗi chính; chữ hiện có dài hơn bị cắt bớt ở cuối.
    #[must_use]
    pub fn with_max_len(mut self, graphemes: usize) -> Self {
        self.max_len = Some(graphemes);
        self.truncate_to_max();
        self.clamp_selection();
        self
    }

    /// Experimental: giới hạn số grapheme, nếu có.
    pub fn max_len(&self) -> Option<usize> {
        self.max_len
    }

    /// Experimental: chuỗi chính (không gồm preedit).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Experimental: vị trí con trỏ (byte, ranh giới grapheme).
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// Experimental: vùng chọn theo byte; rỗng (`caret..caret`) khi không chọn gì.
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    /// Experimental: chữ đang được chọn (rỗng nếu không có vùng chọn).
    pub fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Experimental: preedit hiện có của IME.
    pub fn preedit(&self) -> Option<&Preedit> {
        self.preedit.as_ref()
    }

    /// Experimental: chữ để hiển thị: chuỗi chính có preedit thay cho vùng chọn (hoặc chèn tại con trỏ nếu không chọn gì),
    /// cùng khoảng byte của preedit trong chuỗi đó.
    ///
    /// Đang soạn thì vùng chọn chỉ bị **che** trong kết quả này; [`TextEditState::text`] và
    /// [`TextEditState::selection`] vẫn giữ nguyên cho tới khi IME chốt bằng [`EditCommand::Insert`] (hoặc huỷ, khi đó
    /// vùng chọn hiện lại). Không có preedit thì khoảng là `None`.
    pub fn display(&self) -> (String, Option<Range<usize>>) {
        match &self.preedit {
            None => (self.text.clone(), None),
            Some(p) => {
                let sel = self.selection();
                let mut shown = String::with_capacity(self.text.len() + p.text.len());
                shown.push_str(&self.text[..sel.start]);
                shown.push_str(&p.text);
                shown.push_str(&self.text[sel.end..]);
                (shown, Some(sel.start..sel.start + p.text.len()))
            }
        }
    }

    /// Experimental: đặt chuỗi chính theo giá trị do app điều khiển.
    ///
    /// - Giá trị trùng chuỗi hiện có thì **không làm gì** (giữ nguyên con trỏ, vùng chọn và preedit), để app phản chiếu
    ///   lại `on_change` mà không phá phiên IME.
    /// - Giá trị khác thì ký tự điều khiển và ngắt dòng bị loại (quy tắc một dòng của module), chữ bị cắt theo `max_len`, con trỏ và điểm neo được kẹp về ranh giới
    ///   grapheme trong chuỗi mới. Preedit được giữ nguyên.
    pub fn set_text(&mut self, text: impl Into<String>) {
        let text = text.into();
        let text = normalized(&text, None);
        if text == self.text {
            return;
        }
        self.text = text.into_owned();
        self.truncate_to_max();
        self.clamp_selection();
    }

    /// Experimental: áp một lệnh và báo những gì đã đổi.
    pub fn apply(&mut self, cmd: EditCommand) -> EditOutcome {
        let text_before = self.text.clone();
        let caret_before = (self.caret, self.anchor);
        let preedit_before = self.preedit.clone();

        match cmd {
            EditCommand::SetPreedit(preedit) => self.set_preedit(preedit),
            EditCommand::Insert(s) => {
                self.preedit = None;
                self.insert(&s);
            }
            other => {
                self.preedit = None;
                self.apply_non_preedit(other);
            }
        }

        EditOutcome {
            text_changed: self.text != text_before,
            caret_moved: (self.caret, self.anchor) != caret_before,
            preedit_changed: self.preedit != preedit_before,
        }
    }

    fn apply_non_preedit(&mut self, cmd: EditCommand) {
        match cmd {
            EditCommand::Backspace => {
                if !self.delete_selection() {
                    let start = self.step(self.caret, Direction::Backward);
                    self.delete_range(start..self.caret);
                }
            }
            EditCommand::Delete => {
                if !self.delete_selection() {
                    let end = self.step(self.caret, Direction::Forward);
                    self.delete_range(self.caret..end);
                }
            }
            EditCommand::DeleteWordBackward => {
                if !self.delete_selection() {
                    let start = word_left(&self.text, self.caret);
                    self.delete_range(start..self.caret);
                }
            }
            EditCommand::DeleteWordForward => {
                if !self.delete_selection() {
                    let end = word_right(&self.text, self.caret);
                    self.delete_range(self.caret..end);
                }
            }
            EditCommand::Move { motion, select } => self.move_caret(motion, select),
            EditCommand::SelectAll => {
                self.anchor = 0;
                self.caret = self.text.len();
            }
            EditCommand::SetCaret { byte, select } => {
                let to = floor_grapheme(&self.text, byte);
                self.place_caret(to, select);
            }
            EditCommand::ClearPreedit => {}
            // `Insert` và `SetPreedit` đã xử lý ở `apply`; biến thể tương lai thì không làm gì.
            _ => {}
        }
    }

    fn set_preedit(&mut self, preedit: Preedit) {
        if preedit.text.is_empty() {
            self.preedit = None;
            return;
        }
        let preedit = single_line_preedit(&preedit);
        if preedit.text.is_empty() {
            self.preedit = None;
            return;
        }
        // Không đụng tới chuỗi chính hay vùng chọn: văn bản bị thay thế chỉ mất khi IME chốt (`Insert`), nên huỷ
        // preedit luôn khôi phục nguyên trạng. `display` vẽ preedit đè lên vùng chọn.
        self.preedit = Some(preedit.normalized());
    }

    fn insert(&mut self, s: &str) {
        let s = single_line_text(s);
        if s.is_empty() {
            return;
        }
        let sel = self.selection();
        let kept = self.text.len() - sel.len();
        // Cắt phần chèn cho vừa `max_len`, đếm theo grapheme. Chỗ ghép với hai phía có thể nhập grapheme
        // (dấu tổ hợp, ZWJ, cờ), mỗi chỗ ghép làm số grapheme giảm tối đa 1; nên chừa dư 2 rồi để vòng co kiểm lại.
        let mut take = text_index::grapheme_count(&s);
        if let Some(max) = self.max_len {
            let remaining = max
                .saturating_sub(text_index::grapheme_count(&self.text) - self.selected_graphemes());
            take = take.min(remaining.saturating_add(2));
        }
        let mut piece = first_graphemes(&s, take).to_owned();
        // Ghép với hai phía có thể làm hai grapheme nhập một hoặc đổi số lượng; co dần cho tới khi vừa.
        loop {
            let mut candidate = String::with_capacity(kept + piece.len());
            candidate.push_str(&self.text[..sel.start]);
            candidate.push_str(&piece);
            candidate.push_str(&self.text[sel.end..]);
            let fits = self
                .max_len
                .is_none_or(|max| text_index::grapheme_count(&candidate) <= max);
            if fits || piece.is_empty() {
                if piece.is_empty() && !fits {
                    // Chuỗi hiện tại đã vượt giới hạn: không đụng tới.
                    return;
                }
                let caret = sel.start + piece.len();
                self.text = candidate;
                self.caret = ceil_grapheme(&self.text, caret);
                self.anchor = self.caret;
                return;
            }
            let n = text_index::grapheme_count(&piece) - 1;
            piece = first_graphemes(&piece, n).to_owned();
        }
    }

    fn selected_graphemes(&self) -> usize {
        text_index::grapheme_count(self.selected_text())
    }

    fn move_caret(&mut self, motion: Motion, select: bool) {
        let sel = self.selection();
        let to = match motion {
            // Không giữ Shift mà đang có vùng chọn: Trái/Phải thu về mép tương ứng, không đi thêm.
            Motion::Left if !select && !sel.is_empty() => sel.start,
            Motion::Right if !select && !sel.is_empty() => sel.end,
            Motion::Left => self.step(self.caret, Direction::Backward),
            Motion::Right => self.step(self.caret, Direction::Forward),
            Motion::WordLeft => word_left(&self.text, self.caret),
            Motion::WordRight => word_right(&self.text, self.caret),
            Motion::Home => 0,
            Motion::End => self.text.len(),
        };
        self.place_caret(to, select);
    }

    fn place_caret(&mut self, to: usize, select: bool) {
        self.caret = to;
        if !select {
            self.anchor = to;
        }
    }

    /// Ranh giới grapheme liền kề `from` theo hướng cho trước; đứng yên ở hai đầu.
    fn step(&self, from: usize, dir: Direction) -> usize {
        let next = match dir {
            Direction::Forward => text_index::next_grapheme(&self.text, from),
            Direction::Backward => text_index::prev_grapheme(&self.text, from),
        };
        next.ok().flatten().unwrap_or(from)
    }

    /// Xoá vùng chọn; trả `true` nếu có vùng chọn để xoá.
    fn delete_selection(&mut self) -> bool {
        let sel = self.selection();
        if sel.is_empty() {
            return false;
        }
        self.delete_range(sel);
        true
    }

    fn delete_range(&mut self, range: Range<usize>) {
        if range.is_empty() {
            return;
        }
        self.text.replace_range(range.clone(), "");
        self.caret = floor_grapheme(&self.text, range.start);
        self.anchor = self.caret;
    }

    /// Cắt `self.text` theo `max_len` bằng [`first_graphemes`] (quy tắc cắt chung với [`normalized`]). `self.text` đã qua
    /// [`single_line_text`] ở mọi nơi gọi (`with_max_len` sau `new`, `set_text` sau `normalized`), nên chỉ cắt grapheme,
    /// không lọc lại; không có giới hạn thì không duyệt chuỗi (Codex
    /// u8b-r8 #3: đường đồng bộ giá trị không giới hạn quét chuỗi đúng một lần).
    fn truncate_to_max(&mut self) {
        let Some(max) = self.max_len else {
            return;
        };
        let keep = first_graphemes(&self.text, max).len();
        self.text.truncate(keep);
    }

    fn clamp_selection(&mut self) {
        self.caret = floor_grapheme(&self.text, self.caret);
        self.anchor = floor_grapheme(&self.text, self.anchor);
    }
}

/// Ánh xạ phím sang lệnh soạn thảo theo quy ước Windows; `None` nếu phím không phải lệnh soạn thảo.
///
/// Experimental. Bảng ánh xạ (Alt và phím logo luôn cho `None`, để AltGr và phím tắt hệ thống không bị nuốt):
///
/// | Phím | Lệnh |
/// |---|---|
/// | `Backspace` / `Ctrl+Backspace` | `Backspace` / `DeleteWordBackward` |
/// | `Delete` / `Ctrl+Delete` | `Delete` / `DeleteWordForward` |
/// | `Shift+Delete` | `None` (dành cho "cắt" của clipboard) |
/// | `←` `→` | `Move { Left, Right }` |
/// | `Ctrl+←` `Ctrl+→` | `Move { WordLeft, WordRight }` |
/// | `Home` `End` (kể cả kèm Ctrl) | `Move { Home, End }` |
/// | thêm `Shift` vào các phím di chuyển | cùng lệnh với `select: true` |
/// | `Ctrl+A` | `SelectAll` |
///
/// Chữ gõ thường (không Ctrl) không phải lệnh: nó tới qua sự kiện nhập văn bản và được chèn bằng
/// [`EditCommand::Insert`]. `Ctrl+Shift+A`, các `Ctrl+chữ` khác, mũi tên lên/xuống, `Enter`, `Tab`, `Escape`, phím chức
/// năng và [`Key::Unidentified`] đều cho `None`.
pub fn command_for_key(key: &Key, modifiers: Modifiers) -> Option<EditCommand> {
    if modifiers.alt || modifiers.logo {
        return None;
    }
    let (ctrl, shift) = (modifiers.ctrl, modifiers.shift);
    let motion = |motion| {
        Some(EditCommand::Move {
            motion,
            select: shift,
        })
    };
    match key {
        Key::Named(NamedKey::Backspace) => Some(if ctrl {
            EditCommand::DeleteWordBackward
        } else {
            EditCommand::Backspace
        }),
        Key::Named(NamedKey::Delete) => {
            if shift {
                None
            } else if ctrl {
                Some(EditCommand::DeleteWordForward)
            } else {
                Some(EditCommand::Delete)
            }
        }
        Key::Named(NamedKey::ArrowLeft) => {
            motion(if ctrl { Motion::WordLeft } else { Motion::Left })
        }
        Key::Named(NamedKey::ArrowRight) => motion(if ctrl {
            Motion::WordRight
        } else {
            Motion::Right
        }),
        Key::Named(NamedKey::Home) => motion(Motion::Home),
        Key::Named(NamedKey::End) => motion(Motion::End),
        Key::Character(c) if ctrl && !shift && c.eq_ignore_ascii_case("a") => {
            Some(EditCommand::SelectAll)
        }
        _ => None,
    }
}

#[cfg(test)]
thread_local! {
    /// Số lượt quét tìm ký tự bị loại ([`has_line_breaks`]) của luồng test này: kiểm chi phí của đường đồng bộ giá trị.
    static CONTROL_SCANS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Ký tự bị loại khỏi chữ **một dòng** (quy tắc duy nhất, [`single_line_text`]):
///
/// - mọi ký tự điều khiển (`char::is_control`, nhóm Cc: U+0000–U+001F, U+007F–U+009F), gồm LF, CR, tab, VT U+000B,
///   FF U+000C và NEL U+0085;
/// - mọi ký tự **ngắt bắt buộc** của UAX #14 (lớp BK, CR, LF, NL: U+000A, U+000B, U+000C, U+000D, U+0085, U+2028,
///   U+2029). Ngoài nhóm Cc, lớp đó chỉ còn U+2028 LINE SEPARATOR và U+2029 PARAGRAPH SEPARATOR.
///
/// Ký tự bị **loại**, không thay bằng khoảng trắng: giữ nguyên quy tắc đã có của lõi (`"a\nb"` thành `"ab"`, như HTML
/// "strip newlines" của `<input type=text>`), nên số grapheme của `max_len` và chỉ số con trỏ của preedit ánh xạ thẳng
/// sang chuỗi đã lọc.
fn breaks_single_line(c: char) -> bool {
    c.is_control() || matches!(c, '\u{2028}' | '\u{2029}')
}

/// `s` có ký tự bị loại ([`breaks_single_line`]): **lượt quét cả chuỗi duy nhất** của việc lọc (đếm trong test).
fn has_line_breaks(s: &str) -> bool {
    #[cfg(test)]
    CONTROL_SCANS.with(|n| n.set(n.get() + 1));
    s.chars().any(breaks_single_line)
}

/// Chữ một dòng của `s`: loại mọi ký tự của [`breaks_single_line`]. Hàm **duy nhất** lọc chữ của ô nhập: chuỗi chính
/// (chèn, giá trị của app qua [`normalized`]), preedit của IME và chữ gợi ý (`TextInput::placeholder`), nên không chuỗi
/// nào tới renderer còn ký tự ngắt dòng. Không có gì để loại thì mượn `s`, không cấp phát.
pub(crate) fn single_line_text(s: &str) -> Cow<'_, str> {
    if has_line_breaks(s) {
        Cow::Owned(s.chars().filter(|&c| !breaks_single_line(c)).collect())
    } else {
        Cow::Borrowed(s)
    }
}

/// Chữ chính của một giá trị do app đưa vào: [`single_line_text`] rồi cắt theo `max_len` (grapheme) ở ranh giới
/// grapheme bằng [`first_graphemes`]. Đây là quy tắc DUY NHẤT của chữ hiển thị: [`TextEditState::new`],
/// [`TextEditState::set_text`] và đường vẽ không qua `UiApp` (`TextInput::display_value`) gọi nó;
/// [`TextEditState::with_max_len`] nhận chuỗi đã lọc nên chỉ cắt, qua cùng [`first_graphemes`]
/// (`TextEditState::truncate_to_max`). Nhờ vậy hai đường không thể lệch nhau. Không có gì để loại hay cắt thì mượn `s`,
/// không cấp phát.
pub(crate) fn normalized(s: &str, max_len: Option<usize>) -> Cow<'_, str> {
    let stripped = single_line_text(s);
    let Some(max) = max_len else {
        return stripped;
    };
    // Một lượt dừng sau `max` grapheme (chuỗi ngắn hơn: cả chuỗi, không cắt gì).
    let keep = first_graphemes(&stripped, max).len();
    match stripped {
        Cow::Borrowed(b) => Cow::Borrowed(&b[..keep]),
        Cow::Owned(mut o) => {
            o.truncate(keep);
            Cow::Owned(o)
        }
    }
}

/// Ranh giới grapheme nhỏ nhất không nhỏ hơn `byte` (kẹp về cuối chuỗi nếu `byte` quá lớn).
fn ceil_grapheme(text: &str, byte: usize) -> usize {
    let floor = floor_grapheme(text, byte);
    if floor >= byte {
        return floor;
    }
    text_index::next_grapheme(text, floor)
        .ok()
        .flatten()
        .unwrap_or(text.len())
}

/// Preedit một dòng: [`single_line_text`] trên chữ của IME, và `cursor` ánh xạ lại sang chỉ số byte của chuỗi đã lọc,
/// để khoảng vẫn trỏ đúng các ký tự IME đã chỉ. Khoảng không hợp lệ trên chuỗi gốc (đảo ngược, quá dài, giữa một ký tự)
/// bị bỏ thành `None`.
fn single_line_preedit(preedit: &Preedit) -> Preedit {
    let original = &preedit.text;
    let map = |byte: usize| {
        (byte <= original.len() && original.is_char_boundary(byte))
            .then(|| single_line_text(&original[..byte]).len())
    };
    let cursor = preedit
        .cursor
        .filter(|(start, end)| start <= end)
        .and_then(|(start, end)| Some((map(start)?, map(end)?)));
    Preedit::new(single_line_text(original), cursor)
}

/// `n` grapheme đầu của `s`.
fn first_graphemes(s: &str, n: usize) -> &str {
    let end = text_index::grapheme_to_byte(s, n).unwrap_or(s.len());
    &s[..end]
}

/// Ranh giới grapheme lớn nhất không vượt `byte` (kẹp về cuối chuỗi nếu `byte` quá lớn).
///
/// Chỉ vài lượt duyệt chuỗi, không phụ thuộc số byte phải lùi: lùi từng byte rồi kiểm ranh giới ở mỗi chỗ là bậc hai
/// khi có một grapheme rất dài (chữ gốc + hàng vạn dấu tổ hợp).
fn floor_grapheme(text: &str, byte: usize) -> usize {
    let mut at = byte.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    if text_index::check_grapheme_boundary(text, at).is_ok() {
        return at;
    }
    // `at` nằm giữa một grapheme (nên `0 < at < len`). Ranh giới grapheme trong `text[..at]` trùng với của `text`
    // (UAX #29 chỉ xét chữ liền trước/sau chỗ ngắt), nên grapheme cuối của tiền tố bắt đầu đúng tại ranh giới cần tìm.
    let prefix = &text[..at];
    let last = text_index::grapheme_count(prefix).saturating_sub(1);
    text_index::grapheme_to_byte(prefix, last).unwrap_or(0)
}

fn is_blank(segment: &str) -> bool {
    segment.chars().all(char::is_whitespace)
}

/// Đầu từ liền trước `from`, bỏ qua khoảng trắng (Ctrl+←, Ctrl+Backspace).
fn word_left(text: &str, from: usize) -> usize {
    let mut at = from;
    loop {
        let prev = text_index::word_boundary(text, at, Direction::Backward).unwrap_or(at);
        if prev == at {
            return at;
        }
        if prev > 0 && is_blank(&text[prev..at]) {
            at = prev; // khoảng trắng: đi tiếp về từ phía trước
        } else {
            return prev;
        }
    }
}

/// Đầu từ kế tiếp sau `from`, bỏ qua khoảng trắng đi kèm (Ctrl+→, Ctrl+Delete).
fn word_right(text: &str, from: usize) -> usize {
    let mut at = text_index::word_boundary(text, from, Direction::Forward).unwrap_or(from);
    while at < text.len() {
        let next = text_index::word_boundary(text, at, Direction::Forward).unwrap_or(at);
        if next > at && is_blank(&text[at..next]) {
            at = next;
        } else {
            break;
        }
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_left_skips_blank_segments() {
        let t = "hello  world";
        assert_eq!(word_left(t, 12), 7);
        assert_eq!(word_left(t, 7), 0);
        assert_eq!(word_left(t, 0), 0);
    }

    #[test]
    fn word_right_skips_trailing_blank() {
        let t = "hello  world";
        assert_eq!(word_right(t, 0), 7);
        assert_eq!(word_right(t, 7), 12);
        assert_eq!(word_right(t, 12), 12);
    }

    #[test]
    fn word_helpers_treat_punctuation_as_own_word() {
        let t = "a-b";
        assert_eq!(word_right(t, 0), 1);
        assert_eq!(word_right(t, 1), 2);
        assert_eq!(word_left(t, 3), 2);
    }

    #[test]
    fn floor_grapheme_snaps_back_and_clamps() {
        let t = "ae\u{301}b"; // a, é (e + dấu), b
        assert_eq!(floor_grapheme(t, 2), 1, "giữa e và dấu tổ hợp");
        assert_eq!(floor_grapheme(t, 3), 1, "giữa ký tự nhiều byte của dấu");
        assert_eq!(floor_grapheme(t, 4), 4);
        assert_eq!(floor_grapheme(t, 999), t.len());
    }

    /// Bản tham chiếu chậm: lùi từng byte, kiểm ranh giới ở mỗi chỗ.
    fn floor_grapheme_naive(text: &str, byte: usize) -> usize {
        let mut at = byte.min(text.len());
        while !text.is_char_boundary(at) {
            at -= 1;
        }
        while text_index::check_grapheme_boundary(text, at).is_err() {
            at -= 1;
        }
        at
    }

    #[test]
    fn floor_grapheme_matches_naive_scan_at_every_byte() {
        for text in [
            "",
            "abc",
            "ae\u{301}b",
            "Tie\u{302}\u{301}ng Vie\u{323}\u{302}t",
            "x\u{1F469}\u{200D}\u{1F4BB}y",
            "\u{1F1FB}\u{1F1F3}\u{1F1FB}\u{1F1F3}\u{1F1FB}",
            "\u{1F44D}\u{1F3FD}z",
            "e\u{301}\u{301}\u{301}",
        ] {
            for byte in 0..=text.len() + 2 {
                assert_eq!(
                    floor_grapheme(text, byte),
                    floor_grapheme_naive(text, byte),
                    "{text:?} @ {byte}"
                );
            }
        }
    }

    #[test]
    fn normalized_is_what_the_state_keeps_and_borrows_when_nothing_changes() {
        let family = "\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}";
        let nfd = "e\u{0323}\u{0302}";
        let inputs = [
            "".to_owned(),
            "abcd".to_owned(),
            "a\nb\tc\u{7f}d".to_owned(),
            format!("{nfd}{nfd}x"),
            format!("{family}{family}"),
            format!("a\n{family}\r\nb"),
            "a\u{2028}b\u{2029}c\u{85}d\u{b}e\u{c}f".to_owned(),
        ];
        for text in &inputs {
            for max in [None, Some(0), Some(1), Some(2), Some(9)] {
                let state = match max {
                    Some(n) => TextEditState::new(text.clone()).with_max_len(n),
                    None => TextEditState::new(text.clone()),
                };
                assert_eq!(normalized(text, max), state.text(), "{text:?} {max:?}");
                let mut set = TextEditState::default();
                if let Some(n) = max {
                    set = set.with_max_len(n);
                }
                set.set_text(text.clone());
                assert_eq!(
                    normalized(text, max),
                    set.text(),
                    "set_text {text:?} {max:?}"
                );
            }
        }
        assert!(matches!(normalized("abc", Some(5)), Cow::Borrowed("abc")));
        assert!(matches!(normalized("abc", Some(2)), Cow::Borrowed("ab")));
        assert!(matches!(normalized("a\nb", None), Cow::Owned(_)));
    }

    /// Codex u8b-r9 #2: quy tắc một dòng loại mọi ký tự điều khiển và **mọi** ngắt bắt buộc của UAX #14 (BK, CR, LF, NL,
    /// liệt kê tay), giữ mọi ký tự khác (kể cả khoảng trắng không ngắt, ZWSP, ZWJ, BOM là định dạng chứ không ngắt dòng).
    #[test]
    fn single_line_text_drops_controls_and_every_mandatory_break() {
        let mandatory = [
            '\u{a}', '\u{b}', '\u{c}', '\u{d}', '\u{85}', '\u{2028}', '\u{2029}',
        ];
        for c in mandatory {
            let s = format!("a{c}b");
            assert_eq!(single_line_text(&s), "ab", "U+{:04X}", c as u32);
        }
        for c in ['\u{0}', '\u{9}', '\u{1f}', '\u{7f}', '\u{9f}'] {
            assert_eq!(
                single_line_text(&format!("a{c}b")),
                "ab",
                "U+{:04X}",
                c as u32
            );
        }
        let kept = "a\u{a0}b\u{200b}c\u{200d}d\u{feff}e ệ\u{1F468}\u{200D}\u{1F469}";
        assert!(matches!(single_line_text(kept), Cow::Borrowed(k) if k == kept));
        // Chèn, preedit và giá trị của app đi qua cùng quy tắc.
        let mut state = TextEditState::new("x\u{2028}y");
        assert_eq!(state.text(), "xy");
        state.set_text("p\u{2029}q\u{85}r");
        assert_eq!(state.text(), "pqr");
        state.apply(EditCommand::Move {
            motion: Motion::End,
            select: false,
        });
        state.apply(EditCommand::Insert("1\u{2028}2".to_owned()));
        assert_eq!(state.text(), "pqr12");
        state.apply(EditCommand::SetPreedit(Preedit::new(
            "m\u{2029}n",
            Some((4, 5)),
        )));
        let preedit = state.preedit().expect("preedit");
        assert_eq!(preedit.text, "mn");
        assert_eq!(
            preedit.cursor,
            Some((1, 2)),
            "khoảng ánh xạ sang chuỗi đã lọc"
        );
    }

    /// Codex u8b-r8 #3, kiểm chi phí: đồng bộ một giá trị mới (`set_text`, đường `sync_text_values` mỗi lần dựng lại
    /// `view`) quét chuỗi tìm ký tự điều khiển **đúng một lần**, có hay không có `max_len`; cắt theo `max_len` không lọc
    /// lại chuỗi đã lọc. `with_max_len` trên chữ đã lọc không quét.
    #[test]
    fn syncing_a_value_scans_for_controls_once_with_or_without_a_limit() {
        let scans = || CONTROL_SCANS.with(std::cell::Cell::get);
        let long = "x".repeat(10_000);
        for max in [None, Some(5), Some(20_000)] {
            let mut state = TextEditState::new("ab");
            if let Some(n) = max {
                state = state.with_max_len(n);
            }
            let before = scans();
            state.set_text(format!("{long}y"));
            assert_eq!(scans() - before, 1, "set_text, max {max:?}");
            let kept = if max == Some(5) { 5 } else { 10_001 };
            assert_eq!(state.text().len(), kept, "max {max:?}");
        }
        let state = TextEditState::new(long.clone());
        let before = scans();
        let state = state.with_max_len(3);
        assert_eq!(scans() - before, 0, "with_max_len: chữ đã lọc, chỉ cắt");
        assert_eq!(state.text(), "xxx");
    }

    #[test]
    fn first_graphemes_counts_clusters() {
        assert_eq!(first_graphemes("e\u{301}x", 1), "e\u{301}");
        assert_eq!(first_graphemes("ab", 5), "ab");
        assert_eq!(first_graphemes("ab", 0), "");
    }
}
