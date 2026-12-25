//! The pure text editing core (U8a): state, commands and transformations, independent of layout, fonts or GPU.
//!
//! [`TextEditState`] holds the string, caret position, selection anchor and the text the IME is composing (preedit).
//! Every position is a **UTF-8 byte index on a grapheme boundary** (UAX #29), the same convention as
//! [`macon_engine::text_index`]. So a cluster such as `e` + combining mark, `👩‍💻` or `🇻🇳` is always handled as one
//! unit.
//!
//! Two jobs are outside this core (belonging to the `TextInput` widget, U8b): measuring caret positions on screen and
//! connecting to platform events. This core only takes [`EditCommand`]s and reports [`EditOutcome`]s;
//! [`command_for_key`] maps keys to commands following Windows conventions.
//!
//! General conventions:
//! - Multi-line mode ([`TextEditState::multiline`], for `TextArea`) keeps `\n` and has its own text rules; everything
//!   below is about the default mode.
//! - This is a **single-line** core: all control characters (category Cc: line feed, tab, NEL U+0085, …) and all
//!   mandatory breaks of UAX #14 (plus U+2028, U+2029) are **removed** on every input path (insert, app value,
//!   preedit), by **one** rule (`single_line_text`).
//! - The preedit is owned by the IME. Only `SetPreedit`, `Insert` and the `Undo`/`Redo` pair of [`EditCommand`] treat
//!   it their own way; every other command **cancels the preedit first** and then runs, so the state never gets stuck
//!   if the IME forgets to report the end.
//! - Composing with an IME does not lose selected text: the main string and selection are **kept for the whole
//!   composing session**, the preedit only covers the selection when displayed. Only [`EditCommand::Insert`] (IME
//!   commit) replaces the selection. A pure cancel ([`EditCommand::ClearPreedit`], empty `SetPreedit`) leaves the
//!   string and selection as before composing. Other commands cancel the preedit **then execute** on that restored
//!   state: `Move` can change or collapse the selection, `Backspace` and `Delete` delete the selection (the text stayed
//!   in the main string for the whole composing session).
//! - Undo ([`EditCommand::Undo`], [`EditCommand::Redo`]; `changes/U-TEXT-UNDO.md`): consecutive typing is one step, as
//!   are consecutive backspaces and consecutive forward deletes. Moving the caret, changing operation kind, paste, IME
//!   commit, deleting a selection and deleting a word all break the step. There is a cap on the number of steps
//!   ([`UNDO_MAX_STEPS`]) and bytes ([`UNDO_MAX_BYTES`]). When the app sets a different string
//!   ([`TextEditState::set_text`]) the history is **cleared**: old steps are replacements at positions of a string that
//!   no longer exists. These two commands do not cancel the preedit: while composing they do nothing.
//! - Bad input does not panic: positions outside the string or inside a grapheme are clamped to the nearest earlier
//!   boundary.

use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

use macon_engine::input::{Key, Modifiers, NamedKey};
use macon_engine::text_index::{self, Direction};

mod history;

use history::{Change, History, Step, StepKind};
pub use history::{UNDO_GROUP_BYTES, UNDO_MAX_BYTES, UNDO_MAX_STEPS};

/// Experimental: text being composed by the IME, not yet committed to the main string.
///
/// `cursor` is the byte range `(start, end)` in `text` that the IME wants highlighted or where it puts the caret;
/// `None` means the IME hides the caret. An invalid range (outside the string, reversed, or inside a character) becomes
/// `None` when applied.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Preedit {
    /// Experimental: the composing text (non-empty once applied).
    pub text: String,
    /// Experimental: the IME's caret/highlight range, in bytes within `text`.
    pub cursor: Option<(usize, usize)>,
}

impl Preedit {
    /// Experimental: builds a preedit from the IME's text and caret range.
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

/// Experimental: caret movement direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Motion {
    /// Experimental: back one grapheme.
    Left,
    /// Experimental: forward one grapheme.
    Right,
    /// Experimental: to the start of the current or previous word (Windows convention: skips whitespace).
    WordLeft,
    /// Experimental: to the start of the next word (Windows convention: skips whitespace after the current word).
    WordRight,
    /// Experimental: to the start of the string (single-line core).
    Home,
    /// Experimental: to the end of the string (single-line core).
    End,
}

/// Experimental: one edit command applied to [`TextEditState`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditCommand {
    /// Experimental: inserts text at the caret, replacing the selection if any; also how an IME preedit is committed.
    ///
    /// The caret ends right after the inserted part. If the insertion joins the following text into one grapheme (e.g.
    /// inserting `e` before combining mark U+0301), the caret is after that joined grapheme.
    Insert(String),
    /// Experimental: deletes the selection, or if none the grapheme before the caret.
    Backspace,
    /// Experimental: deletes the selection, or if none the grapheme after the caret.
    Delete,
    /// Experimental: deletes the selection, or if none back to the start of the previous word (Ctrl+Backspace).
    DeleteWordBackward,
    /// Experimental: deletes the selection, or if none up to the start of the next word (Ctrl+Delete).
    DeleteWordForward,
    /// Experimental: moves the caret; `select` keeps the anchor to extend the selection (Shift).
    Move {
        /// Experimental: movement direction.
        motion: Motion,
        /// Experimental: `true` keeps the anchor (extends the selection), `false` collapses the selection to the caret.
        select: bool,
    },
    /// Experimental: selects the whole string.
    SelectAll,
    /// Experimental: puts the caret at the given byte (e.g. from mouse hit-test); `select` keeps the anchor (mouse
    /// drag, Shift+click).
    SetCaret {
        /// Experimental: byte index; clamped to the nearest earlier grapheme boundary.
        byte: usize,
        /// Experimental: `true` keeps the anchor.
        select: bool,
    },
    /// Experimental: the IME reports a new preedit. Empty text is equivalent to [`EditCommand::ClearPreedit`].
    ///
    /// Does not modify the main string, caret or selection: if text is selected the preedit only covers the selection
    /// when displayed ([`TextEditState::display`]), and that text is only replaced when the IME commits with
    /// [`EditCommand::Insert`].
    SetPreedit(Preedit),
    /// Experimental: cancels the preedit without inserting anything (IME ended or cancelled). The main string and the
    /// selection from before composing are intact.
    ClearPreedit,
    /// Experimental: paste: like [`EditCommand::Insert`], but always a separate undo step.
    Paste(String),
    /// Experimental: undoes the latest edit step.
    ///
    /// With a preedit present, or no step left, does nothing: the preedit is **not** cancelled (unlike all other
    /// commands).
    Undo,
    /// Experimental: redoes the step just undone; does nothing in the same cases as [`EditCommand::Undo`].
    Redo,
}

/// Experimental: the result of a command, so the widget knows which event to emit and what to repaint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub struct EditOutcome {
    /// Experimental: the main string changed (`on_change` must be reported to the app).
    pub text_changed: bool,
    /// Experimental: the caret or anchor position changed (compared by byte value, so deleting after the caret does not
    /// count).
    pub caret_moved: bool,
    /// Experimental: the preedit changed (appeared, changed content/caret range, or disappeared).
    pub preedit_changed: bool,
}

/// Ký tự che của [`TextEditState::with_masked`].
const MASK: char = '•';

/// Độ dài byte của phần che cho `s`: một [`MASK`] mỗi grapheme.
fn mask_len(s: &str) -> usize {
    text_index::grapheme_count(s) * MASK.len_utf8()
}

/// `s` đã che: một [`MASK`] mỗi grapheme.
pub(crate) fn mask(s: &str) -> String {
    std::iter::repeat_n(MASK, text_index::grapheme_count(s)).collect()
}

/// Experimental: single-line text editing state. See the module documentation for the index and preedit conventions.
///
/// `==` compares everything visible and all limits, but **not** the undo history.
#[derive(Clone, Default)]
pub struct TextEditState {
    text: String,
    /// Vị trí con trỏ (byte, ranh giới grapheme của `text`).
    caret: usize,
    /// Điểm neo vùng chọn; bằng `caret` khi không có vùng chọn.
    anchor: usize,
    preedit: Option<Preedit>,
    /// Số grapheme tối đa của `text`.
    max_len: Option<usize>,
    /// Chế độ nhiều dòng ([`TextEditState::multiline`]): chữ theo [`multiline_text`], phép grapheme/từ cục bộ theo đoạn.
    multiline: bool,
    /// Số byte tối đa của `text` ([`TextEditState::with_max_bytes`]).
    max_bytes: Option<usize>,
    /// Lịch sử hoàn tác; `None` tới lần sửa đầu. `Arc`: state được chép mỗi sự kiện và mỗi khung.
    history: Option<Arc<History>>,
    /// Từ bước cuối tới giờ không có gì ngắt nó: lần sửa kế có thể gộp vào.
    joinable: bool,
    /// Preedit vừa kết thúc bằng lệnh liền trước: `Insert` kế tiếp là IME chốt chữ (winit phát preedit rỗng rồi mới chốt).
    composed: bool,
    /// Chữ bị che khi hiển thị ([`TextEditState::with_masked`]).
    masked: bool,
}

/// Ignores the history and its two grouping flags. `UiRuntime::set_edit` relies on this comparison to know whether the
/// field paints differently, and only writes the state when it differs: this is correct because every command that records
/// or takes a step changes the string, while a flag left behind only affects where steps break.
impl PartialEq for TextEditState {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            text,
            caret,
            anchor,
            preedit,
            max_len,
            multiline,
            max_bytes,
            history: _,
            joinable: _,
            composed: _,
            masked,
        } = self;
        *text == other.text
            && *caret == other.caret
            && *anchor == other.anchor
            && *preedit == other.preedit
            && *max_len == other.max_len
            && *multiline == other.multiline
            && *max_bytes == other.max_bytes
            && *masked == other.masked
    }
}

impl Eq for TextEditState {}

/// A masked field ([`TextEditState::with_masked`]): prints no text, preedit or byte positions (they reveal the byte length
/// of each character).
impl std::fmt::Debug for TextEditState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut out = f.debug_struct("TextEditState");
        if self.masked {
            return out.field("masked", &true).finish_non_exhaustive();
        }
        out.field("text", &self.text)
            .field("caret", &self.caret)
            .field("anchor", &self.anchor)
            .field("preedit", &self.preedit)
            .field("max_len", &self.max_len)
            .field("multiline", &self.multiline)
            .field("max_bytes", &self.max_bytes)
            .field("history", &self.history)
            .finish_non_exhaustive()
    }
}

impl TextEditState {
    /// Experimental: state with initial text (control characters and line breaks removed, the module's single-line
    /// rule), caret at the end, no selection.
    pub fn new(text: impl Into<String>) -> Self {
        let text = text.into();
        let text = normalized(&text, None).into_owned();
        let end = text.len();
        Self {
            text,
            caret: end,
            anchor: end,
            ..Self::default()
        }
    }

    /// Experimental: **multi-line** state with initial text, caret at the end, no selection.
    ///
    /// Differs from the single-line mode of [`TextEditState::new`] in three points (everything else is the same):
    /// - text follows the multi-line rule (a single function, on every input path: initial text,
    ///   [`TextEditState::set_text`], [`EditCommand::Insert`]): `\r\n` and lone `\r` become `\n`; the other mandatory
    ///   breaks of UAX #14 (U+000B, U+000C, U+0085, U+2028, U+2029) become `\n`; tabs **are kept**; all other control
    ///   characters are removed. The preedit still follows the single-line rule (no paragraph breaks or tabs);
    /// - grapheme and word operations (left/right step, position clamping, Ctrl+←/→, Ctrl+Backspace/Delete) only walk
    ///   the **paragraph** containing the position (`\n` is always its own grapheme and a word boundary per UAX #29),
    ///   giving the same result as on the whole string;
    /// - [`Motion::Home`]/[`Motion::End`] are the start/end of the **string** (Ctrl+Home/End); line start/end and line
    ///   up/down need layout so the widget turns them into [`EditCommand::SetCaret`].
    pub fn multiline(text: impl Into<String>) -> Self {
        let text = text.into();
        let text = multiline_text(&text).into_owned();
        let end = text.len();
        Self {
            text,
            caret: end,
            anchor: end,
            multiline: true,
            ..Self::default()
        }
    }

    /// Experimental: state in multi-line mode ([`TextEditState::multiline`]).
    pub fn is_multiline(&self) -> bool {
        self.multiline
    }

    /// Experimental: sets a limit on the number of **bytes** (UTF-8) user operations can grow the main string to. An
    /// insertion over the limit is cut at a grapheme boundary of the inserted part (no half grapheme inserted).
    ///
    /// Existing text and the app's value ([`TextEditState::set_text`]) are **never truncated**: a string already longer
    /// than the limit is kept, insertion cannot make it longer (replacing a selection: the inserted part is at most the
    /// number of bytes replaced), and deletion works as usual. Undo back to an older string longer than the limit is
    /// allowed. Setting a limit lower than before clears the undo history.
    #[must_use]
    pub fn with_max_bytes(mut self, bytes: usize) -> Self {
        if self.max_bytes.is_none_or(|old| bytes < old) {
            self.clear_history();
        }
        self.max_bytes = Some(bytes);
        self
    }

    /// Experimental: the byte limit, if any.
    pub fn max_bytes(&self) -> Option<usize> {
        self.max_bytes
    }

    /// Experimental: sets a limit on the number of **graphemes** of the main string; existing longer text is cut at the
    /// end. Setting a limit lower than before clears the undo history, so undo never exceeds the limit.
    #[must_use]
    pub fn with_max_len(mut self, graphemes: usize) -> Self {
        if self.max_len.is_none_or(|old| graphemes < old) {
            self.clear_history();
        }
        self.max_len = Some(graphemes);
        self.truncate_to_max();
        self.clamp_selection();
        self
    }

    /// Experimental: turns text masking (password) on or off. Changing the value clears the undo history.
    ///
    /// When masked: [`TextEditState::display`] gives one `•` per grapheme; `Debug` prints no text, caret or selection;
    /// word operations treat the whole string as one word; no undo history is kept. [`TextEditState::text`] and
    /// [`TextEditState::selected_text`] still return the real text.
    #[must_use]
    pub fn with_masked(mut self, masked: bool) -> Self {
        if self.masked != masked {
            self.masked = masked;
            self.clear_history();
        }
        self
    }

    /// Experimental: whether the text is masked when displayed.
    pub fn is_masked(&self) -> bool {
        self.masked
    }

    /// State như người dùng **thấy** nó: ô che thì là bản đã che (chữ, preedit thay bằng [`MASK`], mọi vị trí quy về chuỗi
    /// che), không thì chính nó. Vẽ, hit-test và `Splice` chỉ đọc bản này, nên chữ thật không vào khung đã vẽ. Đưa vị trí
    /// trên bản này về chuỗi thật bằng [`TextEditState::real_byte`].
    pub(crate) fn shown(&self) -> Cow<'_, Self> {
        if !self.masked {
            return Cow::Borrowed(self);
        }
        let preedit = self.preedit.as_ref().map(|p| {
            let at = |byte: usize| mask_len(&p.text[..byte]);
            Preedit::new(mask(&p.text), p.cursor.map(|(a, b)| (at(a), at(b))))
        });
        Cow::Owned(Self {
            text: mask(&self.text),
            caret: mask_len(&self.text[..self.caret]),
            anchor: mask_len(&self.text[..self.anchor]),
            preedit,
            ..Self::default()
        })
    }

    /// Vị trí `byte` trên chữ của [`TextEditState::shown`], quy về chuỗi thật.
    pub(crate) fn real_byte(&self, byte: usize) -> usize {
        if !self.masked {
            return byte;
        }
        first_graphemes(&self.text, byte / MASK.len_utf8()).len()
    }

    /// Bỏ giới hạn số grapheme, giữ mọi thứ khác.
    pub(crate) fn without_max_len(mut self) -> Self {
        self.max_len = None;
        self
    }

    /// Experimental: the grapheme count limit, if any.
    pub fn max_len(&self) -> Option<usize> {
        self.max_len
    }

    /// Experimental: the main string (without the preedit).
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Experimental: the caret position (byte, grapheme boundary).
    pub fn caret(&self) -> usize {
        self.caret
    }

    /// Experimental: the selection in bytes; empty (`caret..caret`) when nothing is selected.
    pub fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    /// Experimental: the selected text (empty if there is no selection).
    pub fn selected_text(&self) -> &str {
        &self.text[self.selection()]
    }

    /// Experimental: the IME's current preedit.
    pub fn preedit(&self) -> Option<&Preedit> {
        self.preedit.as_ref()
    }

    /// Experimental: the text to display: the main string with the preedit replacing the selection (or inserted at the
    /// caret if nothing is selected), plus the preedit's byte range within that string.
    ///
    /// While composing, the selection is only **covered** in this result; [`TextEditState::text`] and
    /// [`TextEditState::selection`] stay unchanged until the IME commits with [`EditCommand::Insert`] (or cancels, when
    /// the selection shows again). Without a preedit the range is `None`. Masked field: text and range are those of the
    /// masked version.
    pub fn display(&self) -> (String, Option<Range<usize>>) {
        if self.masked {
            return self.shown().display();
        }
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

    /// Experimental: sets the main string to the value controlled by the app.
    ///
    /// - The value is first sanitized by the state's text rule:
    ///   - **single-line** (default): control characters and line breaks are removed;
    ///   - **multi-line** ([`TextEditState::multiline`]): `\r\n` and lone `\r` become `\n`, the other mandatory breaks
    ///     (U+000B, U+000C, U+0085, U+2028, U+2029) become `\n`, tabs are kept, other control characters are removed.
    /// - If the sanitized value equals the current string it **does nothing** (keeps caret, selection and preedit), so
    ///   the app can mirror `on_change` back without breaking the IME session.
    /// - A different value replaces the string, then cuts by [`max_len`](Self::max_len) if set (grapheme count, at a
    ///   grapheme boundary); [`max_bytes`](Self::max_bytes) does not cut the app's value. Caret and anchor are clamped
    ///   to grapheme boundaries in the new string. The preedit is kept. The undo history is **cleared**.
    pub fn set_text(&mut self, text: impl Into<String>) {
        let text = text.into();
        let text = if self.multiline {
            multiline_text(&text)
        } else {
            normalized(&text, None)
        };
        if text == self.text {
            return;
        }
        self.text = text.into_owned();
        self.clear_history();
        self.truncate_to_max();
        self.clamp_selection();
    }

    /// Experimental: applies a command and reports what changed.
    pub fn apply(&mut self, cmd: EditCommand) -> EditOutcome {
        if self.preedit.is_some() && matches!(cmd, EditCommand::Undo | EditCommand::Redo) {
            return EditOutcome::default();
        }
        let text_before = self.text.clone();
        let caret_before = (self.caret, self.anchor);
        let preedit_before = self.preedit.clone();
        let composing = self.preedit.is_some() || self.composed;
        let preedit_only = matches!(cmd, EditCommand::SetPreedit(_) | EditCommand::ClearPreedit);

        let change = match cmd {
            EditCommand::SetPreedit(preedit) => {
                self.set_preedit(preedit);
                None
            }
            other => {
                self.preedit = None;
                self.apply_non_preedit(other, composing)
            }
        };

        let outcome = EditOutcome {
            text_changed: self.text != text_before,
            caret_moved: (self.caret, self.anchor) != caret_before,
            preedit_changed: self.preedit != preedit_before,
        };
        match change {
            // Ô che không giữ chữ đã xoá trong bộ nhớ.
            Some(change) if outcome.text_changed && !self.masked => {
                self.record(change, caret_before)
            }
            _ if outcome != EditOutcome::default() => self.joinable = false,
            _ => {}
        }
        self.composed =
            preedit_only && self.preedit.is_none() && (outcome.preedit_changed || self.composed);
        outcome
    }

    /// Lệnh khác `SetPreedit`, sau khi preedit đã gỡ. Trả phép thay vừa làm trên chuỗi chính để ghi vào lịch sử; `None`:
    /// không sửa chữ, hay là hoàn tác/làm lại. `composing`: `Insert` này là IME chốt chữ.
    fn apply_non_preedit(&mut self, cmd: EditCommand, composing: bool) -> Option<Change> {
        let selection = self.selection();
        let (range, kind) = match cmd {
            EditCommand::Insert(s) => {
                let kind = if composing {
                    StepKind::Single
                } else {
                    StepKind::Typing
                };
                return self.insert(&s, kind);
            }
            EditCommand::Paste(s) => return self.insert(&s, StepKind::Single),
            EditCommand::Backspace
            | EditCommand::Delete
            | EditCommand::DeleteWordBackward
            | EditCommand::DeleteWordForward
                if !selection.is_empty() =>
            {
                (selection, StepKind::Single)
            }
            EditCommand::Backspace => {
                let start = self.step(self.caret, Direction::Backward);
                (start..self.caret, StepKind::Backspace)
            }
            EditCommand::Delete => {
                let end = self.step(self.caret, Direction::Forward);
                (self.caret..end, StepKind::Delete)
            }
            EditCommand::DeleteWordBackward => {
                let start = self.word_left();
                (start..self.caret, StepKind::Single)
            }
            EditCommand::DeleteWordForward => {
                let end = self.word_right();
                (self.caret..end, StepKind::Single)
            }
            EditCommand::Move { motion, select } => {
                self.move_caret(motion, select);
                return None;
            }
            EditCommand::SelectAll => {
                self.anchor = 0;
                self.caret = self.text.len();
                return None;
            }
            EditCommand::SetCaret { byte, select } => {
                let to = self.floor(byte);
                self.place_caret(to, select);
                return None;
            }
            EditCommand::Undo => {
                self.travel(true);
                return None;
            }
            EditCommand::Redo => {
                self.travel(false);
                return None;
            }
            // `SetPreedit` đã xử lý ở `apply`; `ClearPreedit` chỉ gỡ preedit.
            EditCommand::SetPreedit(_) | EditCommand::ClearPreedit => return None,
        };
        self.delete_range(range, kind)
    }

    /// Ghi phép thay vừa làm vào lịch sử, gộp vào bước cuối khi chưa có gì ngắt nó.
    fn record(&mut self, change: Change, before: (usize, usize)) {
        let step = Step {
            change,
            before,
            after: self.caret,
        };
        Arc::make_mut(self.history.get_or_insert_default()).push(step, self.joinable);
        self.joinable = true;
    }

    /// Đi một bước trong lịch sử (`back`: hoàn tác), khôi phục chuỗi, con trỏ và vùng chọn của phía đó.
    fn travel(&mut self, back: bool) {
        if self.travel_range(back).is_none() {
            return;
        }
        let Some(step) = self
            .history
            .as_mut()
            .and_then(|h| Arc::make_mut(h).travel(back))
        else {
            return;
        };
        let (range, with) = step.change.applied(back);
        self.text.replace_range(range, with);
        (self.caret, self.anchor) = if back {
            step.before
        } else {
            (step.after, step.after)
        };
    }

    /// Vùng của chuỗi hiện tại mà [`EditCommand::Undo`] (`back`) hay [`EditCommand::Redo`] sẽ thay; `None` nếu không còn
    /// bước nào.
    pub(crate) fn travel_range(&self, back: bool) -> Option<Range<usize>> {
        let step = self.history.as_ref()?.next(back)?;
        Some(step.change.applied(back).0)
    }

    /// Bỏ mọi bước hoàn tác và làm lại: chuỗi vừa đổi ngoài lịch sử.
    fn clear_history(&mut self) {
        self.history = None;
        self.joinable = false;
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

    /// Chèn `s` thay vùng chọn, trong các giới hạn; `None` nếu không chèn gì.
    fn insert(&mut self, s: &str, kind: StepKind) -> Option<Change> {
        let s = if self.multiline {
            multiline_text(s)
        } else {
            single_line_text(s)
        };
        if s.is_empty() {
            return None;
        }
        let sel = self.selection();
        let kept = self.text.len() - sel.len();
        // Trần byte: phần chèn cắt ở ranh giới grapheme của chính nó (số byte không đổi khi ghép với hai phía). Chuỗi đang
        // dài hơn trần (giá trị của app không bị cắt) thì trần là chính độ dài đó: chèn không làm nó dài thêm.
        let s = match self.max_bytes {
            Some(max) => {
                let room = max.max(self.text.len()) - kept;
                let piece = &s[..floor_grapheme_in(&s, room.min(s.len()), self.multiline)];
                if piece.is_empty() {
                    return None;
                }
                Cow::Owned(piece.to_owned())
            }
            None => s,
        };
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
                    return None;
                }
                let caret = sel.start + piece.len();
                let removed = self.text[sel.clone()].to_owned();
                self.text = candidate;
                self.caret = ceil_grapheme(&self.text, caret, self.multiline);
                self.anchor = self.caret;
                return Some(Change {
                    kind,
                    start: sel.start,
                    removed,
                    inserted: piece,
                });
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
            Motion::WordLeft => self.word_left(),
            Motion::WordRight => self.word_right(),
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

    /// Đích của Ctrl+←. Ô che: đầu chuỗi, để không lộ ranh giới từ.
    fn word_left(&self) -> usize {
        if self.masked {
            0
        } else {
            word_left(&self.text, self.caret, self.multiline)
        }
    }

    /// Đích của Ctrl+→. Ô che: cuối chuỗi.
    fn word_right(&self) -> usize {
        if self.masked {
            self.text.len()
        } else {
            word_right(&self.text, self.caret, self.multiline)
        }
    }

    /// Ranh giới grapheme liền kề `from` theo hướng cho trước; đứng yên ở hai đầu.
    fn step(&self, from: usize, dir: Direction) -> usize {
        step_grapheme(&self.text, from, dir, self.multiline)
    }

    /// Ranh giới grapheme lớn nhất không vượt `byte` theo chế độ của state.
    fn floor(&self, byte: usize) -> usize {
        floor_grapheme_in(&self.text, byte, self.multiline)
    }

    /// Xoá `range`, con trỏ về đầu nó; `None` nếu rỗng.
    fn delete_range(&mut self, range: Range<usize>, kind: StepKind) -> Option<Change> {
        if range.is_empty() {
            return None;
        }
        let removed = self.text[range.clone()].to_owned();
        self.text.replace_range(range.clone(), "");
        self.caret = self.floor(range.start);
        self.anchor = self.caret;
        Some(Change {
            kind,
            start: range.start,
            removed,
            inserted: String::new(),
        })
    }

    /// Cắt `self.text` theo `max_len` bằng [`first_graphemes`] (quy tắc cắt chung với [`normalized`]). `self.text` đã qua
    /// [`single_line_text`] ở mọi nơi gọi (`with_max_len` sau `new`, `set_text` sau `normalized`), nên chỉ cắt grapheme,
    /// không lọc lại; không có giới hạn thì không duyệt chuỗi (Codex
    /// u8b-r8 #3: đường đồng bộ giá trị không giới hạn quét chuỗi đúng một lần).
    fn truncate_to_max(&mut self) {
        if let Some(max) = self.max_len {
            let keep = first_graphemes(&self.text, max).len();
            self.text.truncate(keep);
        }
    }

    fn clamp_selection(&mut self) {
        self.caret = self.floor(self.caret);
        self.anchor = self.floor(self.anchor);
    }
}

/// Maps keys to edit commands following Windows conventions; `None` if the key is not an edit command.
///
/// Experimental. Mapping table (Alt and the logo key always give `None`, so AltGr and system shortcuts are not
/// swallowed):
///
/// | Key | Command |
/// |---|---|
/// | `Backspace` / `Ctrl+Backspace` | `Backspace` / `DeleteWordBackward` |
/// | `Delete` / `Ctrl+Delete` | `Delete` / `DeleteWordForward` |
/// | `Shift+Delete` | `None` (clipboard cut: `TextInput` and `TextArea` handle it before this table) |
/// | `←` `→` | `Move { Left, Right }` |
/// | `Ctrl+←` `Ctrl+→` | `Move { WordLeft, WordRight }` |
/// | `Home` `End` (also with Ctrl) | `Move { Home, End }` |
/// | adding `Shift` to the movement keys | the same command with `select: true` |
/// | `Ctrl+A` | `SelectAll` |
/// | `Ctrl+Z` | `Undo` |
/// | `Ctrl+Y`, `Ctrl+Shift+Z` | `Redo` |
///
/// Plain typed text (without Ctrl) is not a command: it arrives through the text input event and is inserted with
/// [`EditCommand::Insert`]. `Ctrl+Shift+A`, other `Ctrl+letter`s, up/down arrows, `Enter`, `Tab`, `Escape`, function
/// keys and [`Key::Unidentified`] all give `None`. Copy, cut, paste (`Ctrl+C`, `Ctrl+X`, `Ctrl+V`, `Ctrl+Insert`,
/// `Shift+Insert`, `Shift+Delete`) are not core commands (they need the host): `TextInput` and `TextArea` handle them.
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
        Key::Character(c) if ctrl && c.eq_ignore_ascii_case("z") => Some(if shift {
            EditCommand::Redo
        } else {
            EditCommand::Undo
        }),
        Key::Character(c) if ctrl && !shift && c.eq_ignore_ascii_case("y") => {
            Some(EditCommand::Redo)
        }
        _ => None,
    }
}

/// Việc clipboard của một phím trong ô nhập ([`clipboard_key`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClipboardKey {
    /// Chép vùng chọn.
    Copy,
    /// Cắt vùng chọn.
    Cut,
    /// Dán.
    Paste,
}

/// Phím clipboard theo quy ước Windows; `None` nếu `key` không phải phím clipboard. Phím bổ trợ phải đúng như bảng (Alt
/// hay phím logo thì `None`, như [`command_for_key`]); chữ không phân biệt hoa thường, như `Ctrl+A`.
///
/// | Phím | Việc |
/// |---|---|
/// | `Ctrl+C`, `Ctrl+Insert` | [`ClipboardKey::Copy`] |
/// | `Ctrl+X`, `Shift+Delete` | [`ClipboardKey::Cut`] |
/// | `Ctrl+V`, `Shift+Insert` | [`ClipboardKey::Paste`] |
///
/// Không chồng với [`command_for_key`]: cả sáu hợp phím cho `None` ở đó.
pub(crate) fn clipboard_key(key: &Key, modifiers: Modifiers) -> Option<ClipboardKey> {
    if modifiers.alt || modifiers.logo {
        return None;
    }
    match (key, modifiers.ctrl, modifiers.shift) {
        (Key::Character(c), true, false) if c.eq_ignore_ascii_case("c") => Some(ClipboardKey::Copy),
        (Key::Character(c), true, false) if c.eq_ignore_ascii_case("x") => Some(ClipboardKey::Cut),
        (Key::Character(c), true, false) if c.eq_ignore_ascii_case("v") => {
            Some(ClipboardKey::Paste)
        }
        (Key::Named(NamedKey::Insert), true, false) => Some(ClipboardKey::Copy),
        (Key::Named(NamedKey::Delete), false, true) => Some(ClipboardKey::Cut),
        (Key::Named(NamedKey::Insert), false, true) => Some(ClipboardKey::Paste),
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

/// Ranh giới grapheme nhỏ nhất không nhỏ hơn `byte` (kẹp về cuối chuỗi nếu `byte` quá lớn); `multiline`: cục bộ theo đoạn.
fn ceil_grapheme(text: &str, byte: usize, multiline: bool) -> usize {
    let floor = floor_grapheme_in(text, byte, multiline);
    if floor >= byte {
        return floor;
    }
    step_grapheme(text, floor, Direction::Forward, multiline)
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

/// Đoạn (không gồm `\n`) chứa `at`: `at` ngay sau một `\n` thuộc đoạn sau. `at` được kẹp vào chuỗi; tìm theo byte
/// (`\n` là ASCII, không bao giờ nằm trong một ký tự nhiều byte), O(độ dài đoạn).
pub(crate) fn paragraph_at(text: &str, at: usize) -> Range<usize> {
    let at = at.min(text.len());
    let bytes = text.as_bytes();
    let start = bytes[..at]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    let end = bytes[at..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(text.len(), |i| at + i);
    start..end
}

/// Ranh giới grapheme liền kề `from` (đã là ranh giới) theo hướng cho trước; đứng yên ở hai đầu. `multiline`: chỉ duyệt
/// đoạn chứa `from` (`\n` là một grapheme riêng: UAX #29 GB4/GB5), cùng kết quả với phép trên cả chuỗi.
fn step_grapheme(text: &str, from: usize, dir: Direction, multiline: bool) -> usize {
    if !multiline {
        let next = match dir {
            Direction::Forward => text_index::next_grapheme(text, from),
            Direction::Backward => text_index::prev_grapheme(text, from),
        };
        return next.ok().flatten().unwrap_or(from);
    }
    let bytes = text.as_bytes();
    match dir {
        Direction::Forward => {
            if from >= text.len() {
                return from;
            }
            if bytes[from] == b'\n' {
                return from + 1;
            }
            let p = paragraph_at(text, from);
            text_index::next_grapheme(&text[p.clone()], from - p.start)
                .ok()
                .flatten()
                .map_or(from, |n| p.start + n)
        }
        Direction::Backward => {
            if from == 0 || from > text.len() {
                return from;
            }
            if bytes[from - 1] == b'\n' {
                return from - 1;
            }
            let p = paragraph_at(text, from);
            text_index::prev_grapheme(&text[p.clone()], from - p.start)
                .ok()
                .flatten()
                .map_or(from, |n| p.start + n)
        }
    }
}

/// [`floor_grapheme`] theo chế độ: `multiline` chỉ duyệt đoạn chứa `byte`.
fn floor_grapheme_in(text: &str, byte: usize, multiline: bool) -> usize {
    if !multiline {
        return floor_grapheme(text, byte);
    }
    let mut at = byte.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    let p = paragraph_at(text, at);
    p.start + floor_grapheme(&text[p.clone()], at - p.start)
}

/// Ranh giới từ (UAX #29) kế tiếp theo `dir` (như `text_index::word_boundary`, `at` là ranh giới grapheme). `multiline`:
/// chỉ duyệt đoạn chứa `at`; `\n` là một đoạn từ riêng (WB3a, WB3b), nên kết quả bằng phép trên cả chuỗi.
fn word_step(text: &str, at: usize, dir: Direction, multiline: bool) -> usize {
    if !multiline {
        return text_index::word_boundary(text, at, dir).unwrap_or(at);
    }
    let bytes = text.as_bytes();
    let at = at.min(text.len());
    match dir {
        Direction::Forward => {
            if at == text.len() {
                return at;
            }
            if bytes[at] == b'\n' {
                return at + 1;
            }
        }
        Direction::Backward => {
            if at == 0 {
                return 0;
            }
            if bytes[at - 1] == b'\n' {
                return at - 1;
            }
        }
    }
    let p = paragraph_at(text, at);
    let local = at - p.start;
    p.start + text_index::word_boundary(&text[p], local, dir).unwrap_or(local)
}

/// Có ký tự mà quy tắc nhiều dòng ([`multiline_text`]) phải đổi hay loại: mọi ký tự điều khiển trừ `\n` và tab, và
/// U+2028, U+2029. Quét theo byte (một lượt) theo khối 64 byte: mỗi khối được lọc thô bằng một phép gộp **không** dừng
/// sớm (trình biên dịch vector hoá được; chuỗi của ô nhiều dòng có thể dài cả MiB và được quét ở mỗi lần sửa), chỉ khối
/// có byte đáng ngờ (điều khiển C0, DEL, byte đầu `0xC2` của C1, byte đầu `0xE2` của U+2028/U+2029) mới được kiểm kỹ.
fn needs_multiline_clean(s: &str) -> bool {
    const CHUNK: usize = 64;
    let b = s.as_bytes();
    let exact = |i: usize| {
        let x = b[i];
        (x < 0x20 && !matches!(x, b'\n' | b'\t'))
            || x == 0x7f
            || (x == 0xc2 && matches!(b.get(i + 1), Some(0x80..=0x9f)))
            || (x == 0xe2
                && b.get(i + 1) == Some(&0x80)
                && matches!(b.get(i + 2), Some(0xa8 | 0xa9)))
    };
    let suspect = |x: u8| {
        ((x < 0x20) & (x != b'\n') & (x != b'\t')) | (x == 0x7f) | (x == 0xc2) | (x == 0xe2)
    };
    let mut start = 0;
    for chunk in b.chunks(CHUNK) {
        if chunk.iter().fold(false, |acc, &x| acc | suspect(x))
            && (start..start + chunk.len()).any(exact)
        {
            return true;
        }
        start += chunk.len();
    }
    false
}

/// Chữ **nhiều dòng** của `s` (quy tắc duy nhất của ô nhiều dòng, xem [`TextEditState::multiline`]): `\r\n` và `\r`
/// đơn thành `\n`; U+000B, U+000C, U+0085, U+2028, U+2029 thành `\n`; tab được giữ; ký tự điều khiển khác bị loại. Không
/// có gì để đổi thì mượn `s`, không cấp phát. Cũng là quy tắc DUY NHẤT của chữ hiển thị của ô nhiều dòng (state và đường
/// vẽ không qua `UiApp`): trần byte không cắt giá trị của app.
pub(crate) fn multiline_text(s: &str) -> Cow<'_, str> {
    if !needs_multiline_clean(s) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\n');
            }
            '\n' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => out.push('\n'),
            '\t' => out.push(c),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    Cow::Owned(out)
}

fn is_blank(segment: &str) -> bool {
    segment.chars().all(char::is_whitespace)
}

/// Đầu từ liền trước `from`, bỏ qua khoảng trắng (Ctrl+←, Ctrl+Backspace); `multiline`: ranh giới từ cục bộ theo đoạn.
fn word_left(text: &str, from: usize, multiline: bool) -> usize {
    let mut at = from;
    loop {
        let prev = word_step(text, at, Direction::Backward, multiline);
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

/// Đầu từ kế tiếp sau `from`, bỏ qua khoảng trắng đi kèm (Ctrl+→, Ctrl+Delete); `multiline`: cục bộ theo đoạn.
fn word_right(text: &str, from: usize, multiline: bool) -> usize {
    let mut at = word_step(text, from, Direction::Forward, multiline);
    while at < text.len() {
        let next = word_step(text, at, Direction::Forward, multiline);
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
        assert_eq!(word_left(t, 12, false), 7);
        assert_eq!(word_left(t, 7, false), 0);
        assert_eq!(word_left(t, 0, false), 0);
    }

    #[test]
    fn word_right_skips_trailing_blank() {
        let t = "hello  world";
        assert_eq!(word_right(t, 0, false), 7);
        assert_eq!(word_right(t, 7, false), 12);
        assert_eq!(word_right(t, 12, false), 12);
    }

    #[test]
    fn word_helpers_treat_punctuation_as_own_word() {
        let t = "a-b";
        assert_eq!(word_right(t, 0, false), 1);
        assert_eq!(word_right(t, 1, false), 2);
        assert_eq!(word_left(t, 3, false), 2);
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

    // ---- Chế độ nhiều dòng (U-MULTILINE-EDITOR) ----

    /// Phép cục bộ theo đoạn cho cùng kết quả với phép trên cả chuỗi, ở mọi byte (kẹp) và mọi ranh giới (bước, từ).
    #[test]
    fn multiline_helpers_match_whole_string_operations_at_every_byte() {
        let texts = [
            "",
            "\n",
            "\n\n",
            "a\nb",
            "ab\n\ncd\n",
            "e\u{301}\n\u{301}x",
            "x\u{1F469}\u{200D}\u{1F4BB}\ny \u{1F1FB}\u{1F1F3}\n\u{1F1FB}",
            "Tie\u{302}\u{301}ng Vie\u{323}\u{302}t\nhai  từ.\n  \n",
            "a.b\nc,d e\n\u{1F44D}\u{1F3FD}",
            "một hai\n  ba",
        ];
        for text in texts {
            for byte in 0..=text.len() + 1 {
                assert_eq!(
                    floor_grapheme_in(text, byte, true),
                    floor_grapheme(text, byte),
                    "floor {text:?} @ {byte}"
                );
            }
            let count = text_index::grapheme_count(text);
            let bounds: Vec<usize> = (0..=count)
                .map(|i| text_index::grapheme_to_byte(text, i).expect("ranh giới"))
                .collect();
            for &b in &bounds {
                for dir in [Direction::Forward, Direction::Backward] {
                    assert_eq!(
                        step_grapheme(text, b, dir, true),
                        step_grapheme(text, b, dir, false),
                        "step {text:?} @ {b} {dir:?}"
                    );
                    assert_eq!(
                        word_step(text, b, dir, true),
                        word_step(text, b, dir, false),
                        "word {text:?} @ {b} {dir:?}"
                    );
                }
                assert_eq!(word_left(text, b, true), word_left(text, b, false));
                assert_eq!(word_right(text, b, true), word_right(text, b, false));
                assert_eq!(ceil_grapheme(text, b, true), b);
            }
        }
        // Ctrl+← ở đầu đoạn: bỏ qua khoảng trắng và `\n`, về đầu từ cuối của đoạn trước.
        assert_eq!(word_left("một hai\n  ba", 12, true), 6);
    }

    #[test]
    fn multiline_text_normalizes_breaks_and_drops_other_controls() {
        assert_eq!(multiline_text("a\r\nb\rc\nd"), "a\nb\nc\nd");
        assert_eq!(
            multiline_text("1\u{b}2\u{c}3\u{85}4\u{2028}5\u{2029}6"),
            "1\n2\n3\n4\n5\n6"
        );
        assert_eq!(multiline_text("t\ta\u{0}b\u{7f}c\u{9f}d"), "t\tabcd");
        // Chỉ có tab thì không có gì để đổi: mượn, không cấp phát.
        assert!(matches!(multiline_text("a\tb"), Cow::Borrowed("a\tb")));
        assert_eq!(multiline_text("\r\r\n\n"), "\n\n\n");
        let kept = "a\nb ệ\u{1F468}\u{200D}\u{1F469} \u{a0}\u{200b}";
        assert!(matches!(multiline_text(kept), Cow::Borrowed(k) if k == kept));
        let mut s = TextEditState::multiline("x\r\ny");
        assert!(s.is_multiline() && !TextEditState::new("x").is_multiline());
        assert_eq!(s.text(), "x\ny");
        s.set_text("p\rq");
        assert_eq!(s.text(), "p\nq");
        s.apply(EditCommand::Insert("1\r\n2".to_owned()));
        assert_eq!(s.text(), "p\nq1\n2");
        // Preedit vẫn một dòng.
        s.apply(EditCommand::SetPreedit(Preedit::new("m\n\tn", None)));
        assert_eq!(s.preedit().expect("preedit").text, "mn");
        // Chế độ một dòng không đổi: ngắt dòng và tab bị loại.
        let mut one = TextEditState::new("a\tb");
        one.apply(EditCommand::Insert("\n\t".to_owned()));
        assert_eq!(one.text(), "ab");
    }

    #[test]
    fn multiline_clean_check_matches_a_char_level_definition_at_every_chunk_offset() {
        // Định nghĩa tham chiếu theo ký tự: điều khiển trừ `\n` và tab, hay U+2028/U+2029.
        let reference = |s: &str| {
            s.chars().any(|c| {
                (c.is_control() && !matches!(c, '\n' | '\t'))
                    || matches!(c, '\u{2028}' | '\u{2029}')
            })
        };
        let pieces = [
            "a",
            "ệ",
            "\n",
            "\r",
            "\t",
            "\u{7f}",
            "\u{85}",
            "\u{9f}",
            "\u{a0}",
            "©",
            "–",
            "\u{2028}",
            "\u{2029}",
            "\u{2027}",
            "\u{202a}",
            "\u{2000}",
            "👩\u{200d}💻",
            "\u{0}",
        ];
        let mut seed = 0x51ED_u64;
        let mut next = |n: usize| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) as usize) % n
        };
        for _ in 0..4000 {
            // Đệm ASCII dài tuỳ ý để mảnh đáng ngờ rơi vào mọi vị trí trong khối 64 byte, kể cả vắt qua hai khối.
            let mut s = "x".repeat(next(140));
            for _ in 0..next(4) {
                s.push_str(pieces[next(pieces.len())]);
                s.push_str(&"y".repeat(next(70)));
            }
            assert_eq!(needs_multiline_clean(&s), reference(&s), "{s:?}");
        }
    }

    #[test]
    fn multiline_enter_inserts_a_break_and_backspace_joins_paragraphs() {
        let mut s = TextEditState::multiline("ab");
        s.apply(EditCommand::SetCaret {
            byte: 1,
            select: false,
        });
        s.apply(EditCommand::Insert("\n".to_owned()));
        assert_eq!((s.text(), s.caret()), ("a\nb", 2));
        s.apply(EditCommand::Backspace);
        assert_eq!((s.text(), s.caret()), ("ab", 1));
        // Chữ tổ hợp NFD hai phía ngắt đoạn: xoá `\n` rồi đúng một grapheme.
        let mut s = TextEditState::multiline("e\u{301}\ne\u{301}");
        s.apply(EditCommand::SetCaret {
            byte: 4,
            select: false,
        });
        s.apply(EditCommand::Backspace);
        assert_eq!((s.text(), s.caret()), ("e\u{301}e\u{301}", 3));
        s.apply(EditCommand::Backspace);
        assert_eq!((s.text(), s.caret()), ("e\u{301}", 0));
        // Delete ở cuối đoạn nối đoạn sau.
        let mut s = TextEditState::multiline("a\n\u{1F469}\u{200D}\u{1F4BB}");
        s.apply(EditCommand::SetCaret {
            byte: 1,
            select: false,
        });
        s.apply(EditCommand::Delete);
        assert_eq!(s.text(), "a\u{1F469}\u{200D}\u{1F4BB}");
        s.apply(EditCommand::Delete);
        assert_eq!(s.text(), "a", "emoji ZWJ là một grapheme");
    }

    #[test]
    fn max_bytes_cuts_on_grapheme_boundaries() {
        let mut s = TextEditState::multiline("").with_max_bytes(5);
        assert_eq!(s.max_bytes(), Some(5));
        s.apply(EditCommand::Insert(
            "ab\u{1F468}\u{200D}\u{1F469}".to_owned(),
        ));
        assert_eq!(
            s.text(),
            "ab",
            "emoji ZWJ 11 byte không vừa: không chèn nửa"
        );
        s.apply(EditCommand::Insert("e\u{301}x".to_owned()));
        assert_eq!(s.text(), "abe\u{301}");
        let out = s.apply(EditCommand::Insert("y".to_owned()));
        assert!(!out.text_changed && s.text() == "abe\u{301}");
        // Chọn rồi chèn: chỗ trống tính cả vùng bị thay.
        let mut s = TextEditState::multiline("abcd").with_max_bytes(4);
        s.apply(EditCommand::SelectAll);
        s.apply(EditCommand::Insert("wxyz!".to_owned()));
        assert_eq!(s.text(), "wxyz");
    }

    /// Trần byte chỉ chặn thao tác của người dùng làm chuỗi dài thêm: giá trị của app vượt trần còn nguyên ở mọi đường
    /// vào, xoá và thay bằng chữ không dài hơn vẫn chạy (ui#67).
    #[test]
    fn max_bytes_never_cuts_the_app_value_and_only_blocks_growth() {
        let mut s = TextEditState::multiline("abcdefgh").with_max_bytes(4);
        assert_eq!((s.text(), s.caret()), ("abcdefgh", 8));
        s.set_text("12345678\t9");
        assert_eq!(s.text(), "12345678\t9");
        let out = s.apply(EditCommand::Insert("x".to_owned()));
        assert_eq!((out, s.text()), (EditOutcome::default(), "12345678\t9"));
        // Thay vùng chọn: tối đa bằng đúng số byte bị thay.
        s.apply(EditCommand::SetCaret {
            byte: 0,
            select: false,
        });
        s.apply(EditCommand::SetCaret {
            byte: 3,
            select: true,
        });
        s.apply(EditCommand::Insert("wxyz".to_owned()));
        assert_eq!(s.text(), "wxy45678\t9");
        // Chữ không vừa chỗ của vùng chọn: không chèn, vùng chọn không mất.
        s.apply(EditCommand::SetCaret {
            byte: 2,
            select: true,
        });
        let out = s.apply(EditCommand::Insert("ệ".to_owned()));
        assert!(!out.text_changed);
        assert_eq!(s.selected_text(), "y");
        s.apply(EditCommand::Backspace);
        assert_eq!(s.text(), "wx45678\t9");
        // Dưới trần thì trần có hiệu lực như thường.
        s.apply(EditCommand::SelectAll);
        s.apply(EditCommand::Insert("a".to_owned()));
        s.apply(EditCommand::Insert("bcdefgh".to_owned()));
        assert_eq!(s.text(), "abcd");
    }

    #[test]
    fn paragraph_at_finds_the_paragraph_around_a_byte() {
        let t = "ab\n\ncd";
        assert_eq!(paragraph_at(t, 0), 0..2);
        assert_eq!(paragraph_at(t, 2), 0..2);
        assert_eq!(paragraph_at(t, 3), 3..3);
        assert_eq!(paragraph_at(t, 4), 4..6);
        assert_eq!(paragraph_at(t, 99), 4..6);
        assert_eq!(paragraph_at("", 0), 0..0);
    }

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

    /// Sáu hợp phím của clipboard theo quy ước Windows; chữ không phân biệt hoa thường; phím bổ trợ phải đúng.
    #[test]
    fn clipboard_keys_follow_the_windows_convention() {
        let ch = |c: &str| Key::Character(c.into());
        let named = Key::Named;
        let ctrl = mods(true, false, false, false);
        let shift = mods(false, true, false, false);
        for (key, m, want) in [
            (ch("c"), ctrl, ClipboardKey::Copy),
            (ch("C"), ctrl, ClipboardKey::Copy),
            (named(NamedKey::Insert), ctrl, ClipboardKey::Copy),
            (ch("x"), ctrl, ClipboardKey::Cut),
            (ch("X"), ctrl, ClipboardKey::Cut),
            (named(NamedKey::Delete), shift, ClipboardKey::Cut),
            (ch("v"), ctrl, ClipboardKey::Paste),
            (ch("V"), ctrl, ClipboardKey::Paste),
            (named(NamedKey::Insert), shift, ClipboardKey::Paste),
        ] {
            assert_eq!(clipboard_key(&key, m), Some(want), "{key:?} {m:?}");
            // Lệnh soạn thảo của cùng phím vẫn là `None`: hai bảng không chồng nhau.
            assert_eq!(command_for_key(&key, m), None, "{key:?} {m:?}");
        }
        for (key, m) in [
            (ch("v"), mods(true, true, false, false)),
            (ch("c"), mods(true, false, true, false)),
            (ch("c"), mods(true, false, false, true)),
            (ch("c"), mods(false, false, false, false)),
            (ch("a"), ctrl),
            (named(NamedKey::Insert), mods(false, false, false, false)),
            (named(NamedKey::Insert), mods(true, true, false, false)),
            (named(NamedKey::Delete), mods(true, true, false, false)),
            (named(NamedKey::Delete), mods(false, true, true, false)),
            (named(NamedKey::Delete), ctrl),
        ] {
            assert_eq!(clipboard_key(&key, m), None, "{key:?} {m:?}");
        }
    }
}
