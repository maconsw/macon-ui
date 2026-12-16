//! [`Placement`]: vị trí nội dung của `Modal`, dữ liệu của `ElementKind::Modal`. Đường dẫn công khai là
//! `macon_ui::widgets::modal::Placement`.

/// Experimental: Vị trí của nội dung modal trong vùng của lớp phủ.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Placement {
    /// Giữa vùng phủ (hộp xác nhận).
    Center,
    /// Giữa theo chiều ngang, cách mép trên `offset` dp (bảng lệnh).
    TopCenter {
        /// Khoảng cách tới mép trên (dp); giá trị không hợp lệ (âm, NaN, vô hạn) coi là 0. Lớn hơn chỗ trống thì nội
        /// dung bám mép dưới của vùng phủ: nội dung không bao giờ bị đẩy ra ngoài. Nội dung cao `Fill` đầy phần dưới
        /// offset nhưng không thấp hơn chiều cao tự nhiên của nó: offset không bao giờ ép nội dung về 0.
        offset: f32,
    },
}
