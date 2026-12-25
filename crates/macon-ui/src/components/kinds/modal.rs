//! [`Placement`]: vị trí nội dung của `Modal`, dữ liệu của `ElementKind::Modal`. Đường dẫn công khai là
//! `macon_ui::widgets::modal::Placement`.

/// Experimental: Position of the modal content within the overlay area.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Placement {
    /// Center of the overlay area (confirmation box).
    Center,
    /// Centered horizontally, `offset` dp from the top edge (command palette).
    TopCenter {
        /// Distance to the top edge (dp); an invalid value (negative, NaN, infinite) counts as 0. If larger than the
        /// free space the content sticks to the bottom edge of the overlay area: the content is never pushed out.
        /// `Fill` height content fills the part below the offset but is no shorter than its natural height: the offset
        /// never forces the content to 0.
        offset: f32,
    },
}
