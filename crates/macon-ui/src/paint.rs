//! Vẽ cây phần tử đã có layout thành [`DisplayList`] của engine.
//!
//! Hiện là bản **giữ chỗ** (U-SKEL): chỉ vẽ một hình chữ nhật nền theo theme. U4 thay bằng vẽ Panel/Label/Button.

use crate::components::Element;
use crate::engine::display_list::{DisplayList, RectPrimitive};
use crate::id::WidgetId;
use crate::layouts::LayoutTree;
use crate::runtime::UiRuntime;
use crate::themes::Theme;
use std::fmt;

/// Experimental: Đầu vào của [`paint`].
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct PaintInput<'a> {
    /// Theme dùng để lấy màu, cỡ chữ...
    pub theme: &'a Theme,
    /// Hệ số tỉ lệ (pixel vật lý trên dp).
    pub scale_factor: f32,
    /// Widget đang giữ focus, nếu có.
    pub focused: Option<&'a WidgetId>,
    /// Cửa sổ đang có focus (khi không, vòng focus vẽ nhạt hơn hoặc ẩn).
    pub window_focused: bool,
}

impl<'a> PaintInput<'a> {
    /// Experimental: Đầu vào với `theme` và `scale_factor`; chưa có widget focus, cửa sổ coi là đang có focus.
    pub fn new(theme: &'a Theme, scale_factor: f32) -> Self {
        Self {
            theme,
            scale_factor,
            focused: None,
            window_focused: true,
        }
    }

    /// Experimental: Đặt widget đang focus.
    #[must_use]
    pub fn with_focused(mut self, focused: Option<&'a WidgetId>) -> Self {
        self.focused = focused;
        self
    }

    /// Experimental: Đặt trạng thái focus của cửa sổ.
    #[must_use]
    pub fn with_window_focused(mut self, window_focused: bool) -> Self {
        self.window_focused = window_focused;
        self
    }
}

/// Experimental: Lỗi của [`paint`].
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum PaintError {
    /// Không dựng được nhóm clip (hình hỏng hoặc lồng quá `MAX_CLIP_DEPTH`).
    Clip(String),
}

impl fmt::Display for PaintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Clip(why) => write!(f, "nhóm clip không hợp lệ: {why}"),
        }
    }
}

impl std::error::Error for PaintError {}

/// Experimental: Dựng `DisplayList` cho cây `root` với `layout` đã tính. **Bản giữ chỗ**: một hình chữ
/// nhật nền (màu `background` của theme) phủ nút gốc; layout rỗng hoặc gốc có diện tích 0 thì trả danh sách
/// rỗng. Không panic với đầu vào bất kỳ.
pub fn paint<Msg>(
    root: &Element<Msg>,
    layout: &LayoutTree,
    runtime: &UiRuntime,
    input: &PaintInput<'_>,
) -> Result<DisplayList, PaintError> {
    let _ = (root, runtime); // U4 dùng cây phần tử và state hover/press.
    let mut list = DisplayList::new();
    if let Some(node) = layout.nodes().first() {
        let size = node.rect.size;
        if size.width > 0.0 && size.height > 0.0 {
            list.push_rect(RectPrimitive::new(node.rect, input.theme.colors.background));
        }
    }
    Ok(list)
}
