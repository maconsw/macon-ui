//! Lịch sử hoàn tác của [`TextEditState`](super::TextEditState): các bước sửa dạng "thay `removed` tại `start` bằng
//! `inserted`", có trần số bước và số byte (U-TEXT-UNDO).
//!
//! Lịch sử chỉ đúng với chuỗi mà nó được ghi trên đó: mỗi bước là một phép thay tại vị trí byte cố định. Vì vậy mọi đường
//! đổi chuỗi hoặc ghi một bước, hoặc xoá lịch sử (`TextEditState::clear_history`).

use std::collections::VecDeque;
use std::ops::Range;
use std::sync::Arc;

/// Experimental: the maximum number of steps an input remembers for undo and redo; beyond that the oldest is dropped.
pub const UNDO_MAX_STEPS: usize = 256;

/// Experimental: the maximum total UTF-8 bytes of text (removed and inserted) that one input's history keeps: 2 MiB.
/// Beyond that the oldest step is dropped; a step larger than the whole cap cannot be kept, and every step before it
/// is dropped too.
pub const UNDO_MAX_BYTES: usize = 2 << 20;

/// Experimental: the maximum bytes of one merged step (consecutive typing or deleting); beyond that the rest is a new
/// step.
pub const UNDO_GROUP_BYTES: usize = 4096;

/// Loại của một bước: chỉ hai bước cùng loại, liền nhau, mới gộp được.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StepKind {
    /// Gõ chữ (kể cả khi thay vùng chọn).
    Typing,
    /// Xoá lùi từng grapheme.
    Backspace,
    /// Xoá tới từng grapheme.
    Delete,
    /// Dán, IME chốt, xoá vùng chọn, xoá từ: không gộp với bước nào.
    Single,
}

/// Một phép thay trên chuỗi chính.
#[derive(Clone)]
pub(super) struct Change {
    pub(super) kind: StepKind,
    pub(super) start: usize,
    pub(super) removed: String,
    pub(super) inserted: String,
}

/// Một bước của lịch sử: phép thay cùng con trỏ hai phía.
#[derive(Clone)]
pub(super) struct Step {
    pub(super) change: Change,
    /// (con trỏ, điểm neo) trước bước.
    pub(super) before: (usize, usize),
    /// Con trỏ sau bước (sửa chữ luôn bỏ vùng chọn).
    pub(super) after: usize,
}

impl Step {
    fn bytes(&self) -> usize {
        self.change.removed.len() + self.change.inserted.len()
    }

    /// `next` nối liền được vào bước này. Con trỏ không dời giữa hai bước là điều kiện của người gọi (`join`).
    fn accepts(&self, next: &Step) -> bool {
        let (a, b) = (&self.change, &next.change);
        let adjacent = match a.kind {
            StepKind::Typing => b.removed.is_empty() && b.start == a.start + a.inserted.len(),
            StepKind::Backspace => b.start + b.removed.len() == a.start,
            StepKind::Delete => b.start == a.start,
            StepKind::Single => false,
        };
        a.kind == b.kind && adjacent && self.bytes() + next.bytes() <= UNDO_GROUP_BYTES
    }

    fn absorb(&mut self, next: Step) {
        let change = next.change;
        match change.kind {
            StepKind::Backspace => {
                self.change.start = change.start;
                self.change.removed.insert_str(0, &change.removed);
            }
            _ => {
                self.change.removed.push_str(&change.removed);
                self.change.inserted.push_str(&change.inserted);
            }
        }
        self.after = next.after;
    }
}

/// Hai ngăn hoàn tác và làm lại. Bất biến: `bytes` là tổng [`Step::bytes`] của cả hai, `bytes ≤ UNDO_MAX_BYTES`, tổng số
/// bước `≤ UNDO_MAX_STEPS`. Mỗi bước nằm sau `Arc` nên chép lịch sử không chép chữ.
#[derive(Clone, Default)]
pub(super) struct History {
    undo: VecDeque<Arc<Step>>,
    redo: Vec<Arc<Step>>,
    bytes: usize,
}

/// Chỉ in số đếm: lịch sử giữ cả chữ người dùng đã xoá.
impl std::fmt::Debug for History {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("History")
            .field("undo", &self.undo.len())
            .field("redo", &self.redo.len())
            .field("bytes", &self.bytes)
            .finish()
    }
}

impl History {
    /// Ghi một bước mới: bỏ các bước làm lại, gộp vào bước cuối nếu `join` và nối liền được, rồi giữ trần.
    pub(super) fn push(&mut self, step: Step, join: bool) {
        for dropped in self.redo.drain(..) {
            self.bytes -= dropped.bytes();
        }
        self.bytes += step.bytes();
        match self.undo.back_mut() {
            Some(last) if join && last.accepts(&step) => {
                let last = Arc::make_mut(last);
                last.absorb(step);
                // Gõ lại đúng chữ vừa thay: bước không còn đổi gì.
                if last.change.removed == last.change.inserted {
                    self.bytes -= last.bytes();
                    self.undo.pop_back();
                }
            }
            _ => self.undo.push_back(Arc::new(step)),
        }
        while self.undo.len() > UNDO_MAX_STEPS || self.bytes > UNDO_MAX_BYTES {
            let Some(oldest) = self.undo.pop_front() else {
                break;
            };
            self.bytes -= oldest.bytes();
        }
    }

    /// Bước mà [`History::travel`] theo hướng này sẽ đi qua.
    pub(super) fn next(&self, back: bool) -> Option<&Step> {
        let step = if back {
            self.undo.back()
        } else {
            self.redo.last()
        };
        step.map(Arc::as_ref)
    }

    /// Chuyển bước kế tiếp sang ngăn kia và trả nó. `back`: hoàn tác; không thì làm lại.
    pub(super) fn travel(&mut self, back: bool) -> Option<Arc<Step>> {
        let step = if back {
            self.undo.pop_back()
        } else {
            self.redo.pop()
        }?;
        if back {
            self.redo.push(Arc::clone(&step));
        } else {
            self.undo.push_back(Arc::clone(&step));
        }
        Some(step)
    }
}

impl Change {
    /// Vùng của chuỗi **hiện tại** mà hoàn tác (`back`) hay làm lại phép thay này sẽ thay, và chữ thay vào.
    pub(super) fn applied(&self, back: bool) -> (Range<usize>, &str) {
        let (old, new) = if back {
            (&self.inserted, &self.removed)
        } else {
            (&self.removed, &self.inserted)
        };
        (self.start..self.start + old.len(), new)
    }
}
