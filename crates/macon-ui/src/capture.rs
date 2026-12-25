//! Pointer capture rules (experimental): data types and pure functions; `dispatch` wires them to pointer events.
//!
//! Capture means that one widget receives every pointer event (even when the pointer has left it) from the press
//! until the release. Rules:
//! - There is only one capture at a time; `begin` while another owner exists is an error, it does not steal.
//! - The owner releases it itself with `release`; another widget cannot release it on its behalf.
//! - Capture is CANCELLED when: the owning widget is removed from the tree (`widgets_removed`), the window loses
//!   focus (`window_focus_lost`), a new press arrives while a capture still exists (`press_while_captured`, against
//!   getting stuck when the platform does not send the release outside the window), or the system cancels the touch
//!   (`released_outside`). The cancel functions return the old owner's id (if any) so the caller can report
//!   "capture lost" to that widget (unless the widget has been removed).
//!
//! `PointerLeft` contract (behavior changed in U6): the pointer leaving the window does NOT cancel capture, because
//! dragging a scrollbar, slider or drag-and-drop outside the window must still continue and end with the button
//! release. [`PointerCapture::pointer_left`] is kept so callers need not change, but it always returns `None` and
//! changes nothing. Whether the engine sends the release outside the window has not been checked on a real machine
//! (U2-result, question 1): if it does not, the next press (or losing window focus) is the way out.
//!
//! Cancelled touch (ui#136): the engine reports it with `PointerLeft` and then a primary button release, with no
//! `PointerMoved` in between. A primary button release that arrives while the pointer is outside the window (after
//! `PointerLeft`, with no `PointerMoved` since) therefore CANCELS capture ([`PointerCapture::released_outside`])
//! instead of completing the action. For a mouse dragged outside that still reports `PointerMoved`, or that has
//! come back, the release is an ordinary release.

use crate::id::WidgetId;
use std::fmt;

/// Experimental: Error when starting capture.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum CaptureError {
    /// Another widget is already holding capture.
    AlreadyCaptured {
        /// Current owner.
        owner: WidgetId,
    },
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyCaptured { owner } => {
                write!(f, "the pointer is already captured by {owner}")
            }
        }
    }
}

impl std::error::Error for CaptureError {}

/// Experimental: Pointer capture state: none or a single owner.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PointerCapture {
    owner: Option<WidgetId>,
}

impl PointerCapture {
    /// Experimental: No capture yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Experimental: Current owner, if any.
    pub fn owner(&self) -> Option<&WidgetId> {
        self.owner.as_ref()
    }

    /// Experimental: Start capture for `widget`. A repeated call by the owner itself is valid (changes nothing); when
    /// another owner exists it returns `AlreadyCaptured` and keeps the old owner. This function does NOT check
    /// whether `widget` is in the tree (it only holds data); `UiRuntime::reconcile` cancels the capture of a widget
    /// that no longer exists at the next reconcile, so callers should only `begin` with ids taken from the current
    /// tree.
    pub fn begin(&mut self, widget: WidgetId) -> Result<(), CaptureError> {
        match &self.owner {
            Some(owner) if *owner != widget => Err(CaptureError::AlreadyCaptured {
                owner: owner.clone(),
            }),
            _ => {
                self.owner = Some(widget);
                Ok(())
            }
        }
    }

    /// Experimental: The owner releases capture normally (button release). Returns `true` if `widget` really was the
    /// owner and has released; otherwise changes nothing.
    pub fn release(&mut self, widget: &WidgetId) -> bool {
        if self.owner.as_ref() == Some(widget) {
            self.owner = None;
            true
        } else {
            false
        }
    }

    /// Experimental: Cancel capture if the owner is in `removed` (widgets removed from the tree). Returns the old
    /// owner if cancelled.
    pub fn widgets_removed(&mut self, removed: &[WidgetId]) -> Option<WidgetId> {
        match &self.owner {
            Some(owner) if removed.contains(owner) => self.owner.take(),
            _ => None,
        }
    }

    /// Experimental: Cancel capture when the window loses focus. Returns the old owner, if any.
    pub fn window_focus_lost(&mut self) -> Option<WidgetId> {
        self.owner.take()
    }

    /// Experimental: Cancel capture on a new `PointerButton` `Pressed` while a capture still exists (the previous
    /// release was lost, for example released outside the window without the platform reporting it). Returns the old
    /// owner, if any.
    pub fn press_while_captured(&mut self) -> Option<WidgetId> {
        self.owner.take()
    }

    /// Experimental: Cancel capture when the primary button is released while the pointer is outside the window (the
    /// system cancelled the touch, see the top of the file). Returns the old owner, if any.
    pub fn released_outside(&mut self) -> Option<WidgetId> {
        self.owner.take()
    }

    /// Experimental: The window receives `PointerLeft`. Since U6 this does NOT cancel capture (see the contract at
    /// the top of the file), so it always returns `None` and changes nothing. Kept so old calling code still compiles.
    pub fn pointer_left(&mut self) -> Option<WidgetId> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::id::{Key, WidgetId};

    fn id(n: usize) -> WidgetId {
        WidgetId::root().positional_child(n)
    }

    #[test]
    fn starts_without_capture() {
        assert_eq!(PointerCapture::new().owner(), None);
    }

    #[test]
    fn begin_sets_owner() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.owner(), Some(&id(1)));
    }

    #[test]
    fn only_one_capture_at_a_time() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(
            c.begin(id(2)),
            Err(CaptureError::AlreadyCaptured { owner: id(1) })
        );
        assert_eq!(c.owner(), Some(&id(1)), "chủ cũ không bị cướp");
    }

    #[test]
    fn begin_again_by_owner_is_idempotent() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.begin(id(1)), Ok(()));
    }

    #[test]
    fn only_owner_can_release_normally() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert!(!c.release(&id(2)));
        assert_eq!(c.owner(), Some(&id(1)));
        assert!(c.release(&id(1)));
        assert_eq!(c.owner(), None);
        assert!(!c.release(&id(1)), "đã nhả rồi");
    }

    #[test]
    fn can_capture_again_after_release() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        c.release(&id(1));
        assert_eq!(c.begin(id(2)), Ok(()));
    }

    #[test]
    fn owner_removed_cancels_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.widgets_removed(&[id(0), id(1)]), Some(id(1)));
        assert_eq!(c.owner(), None);
    }

    #[test]
    fn unrelated_removal_keeps_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.widgets_removed(&[id(0), id(2)]), None);
        assert_eq!(c.owner(), Some(&id(1)));
    }

    #[test]
    fn removal_with_no_capture_is_a_noop() {
        let mut c = PointerCapture::new();
        assert_eq!(c.widgets_removed(&[id(1)]), None);
    }

    #[test]
    fn removed_keyed_owner_is_matched_by_full_id() {
        let owner = WidgetId::root().keyed_child(Key::new("drag"));
        let mut c = PointerCapture::new();
        c.begin(owner.clone()).unwrap();
        assert_eq!(c.widgets_removed(std::slice::from_ref(&owner)), Some(owner));
    }

    #[test]
    fn window_focus_lost_cancels_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.window_focus_lost(), Some(id(1)));
        assert_eq!(c.owner(), None);
        assert_eq!(c.window_focus_lost(), None, "lần hai không còn gì để hủy");
    }

    #[test]
    fn pointer_left_no_longer_cancels_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.pointer_left(), None);
        assert_eq!(
            c.owner(),
            Some(&id(1)),
            "kéo ra ngoài cửa sổ vẫn giữ capture"
        );
        assert_eq!(c.pointer_left(), None);
    }

    #[test]
    fn a_release_outside_the_window_cancels_capture() {
        let mut c = PointerCapture::new();
        c.begin(id(1)).unwrap();
        assert_eq!(c.released_outside(), Some(id(1)));
        assert_eq!(c.owner(), None);
        assert_eq!(c.released_outside(), None);
    }

    #[test]
    fn a_new_press_while_captured_cancels_the_stale_capture() {
        let mut c = PointerCapture::new();
        assert_eq!(c.press_while_captured(), None, "không có gì để hủy");
        c.begin(id(1)).unwrap();
        assert_eq!(c.press_while_captured(), Some(id(1)));
        assert_eq!(c.owner(), None);
        assert_eq!(c.begin(id(2)), Ok(()), "capture mới bắt đầu được");
    }
}
