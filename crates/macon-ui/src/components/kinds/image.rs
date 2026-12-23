//! Kiểu mô tả của phần tử ảnh (`Image`) và cỡ tự nhiên của nó (U-IMAGE). Phép đặt ảnh và hàm vẽ ở
//! [`crate::widgets::image`].
//!
//! Widget không sở hữu texture: ứng dụng tạo, giữ và huỷ; UI không bao giờ tự huỷ, kể cả khi phần tử rời cây.

use crate::components::{Element, ElementKind};
use crate::engine::display_list::ImageSampling;
use crate::engine::geometry::Size;
use crate::engine::graphics::texture::{PixelRegion, TextureHandle};
use crate::layout_types::MAX_DIMENSION;

/// Experimental: Texture và cỡ của nó. Không sở hữu texture.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct ImageSource {
    /// `None`: chỗ giữ sẵn (ảnh đang giải mã).
    pub(crate) texture: Option<TextureHandle>,
    pub(crate) width: u32,
    pub(crate) height: u32,
    /// `None`: cả texture.
    pub(crate) region: Option<PixelRegion>,
    pub(crate) density: f32,
}

impl ImageSource {
    /// Experimental: Ảnh từ `texture` cỡ `width × height` pixel.
    pub fn new(texture: TextureHandle, width: u32, height: u32) -> Self {
        Self {
            texture: Some(texture),
            ..Self::placeholder(width, height)
        }
    }

    /// Experimental: Giữ chỗ cho ảnh `width × height` pixel chưa có texture: có cỡ, không vẽ ảnh.
    pub fn placeholder(width: u32, height: u32) -> Self {
        Self {
            texture: None,
            width,
            height,
            region: None,
            density: 1.0,
        }
    }

    /// Experimental: Chỉ dùng vùng `region` (pixel) của ảnh, ví dụ một sprite trong atlas. Cỡ tự nhiên theo vùng; phần
    /// ngoài ảnh bị cắt bỏ, nên vùng nằm hẳn ngoài ảnh có cỡ 0 và không vẽ gì.
    #[must_use]
    pub fn region(mut self, region: PixelRegion) -> Self {
        self.region = Some(region);
        self
    }

    /// Experimental: Số pixel ảnh trên mỗi dp (ảnh `@2x`: `2.0`; mặc định `1.0`). Giá trị không hữu hạn hay ≤ 0 làm
    /// cỡ tự nhiên bằng 0.
    #[must_use]
    pub fn density(mut self, px_per_dp: f32) -> Self {
        self.density = px_per_dp;
        self
    }

    /// Cỡ tự nhiên (dp): `pixel / density`, thu nhỏ giữ tỉ lệ nếu vượt [`MAX_DIMENSION`]. Cỡ pixel 0, `density` hoặc
    /// kết quả không hợp lệ thì `0 × 0`.
    pub(crate) fn natural_size(&self) -> Size {
        let zero = Size::new(0.0, 0.0);
        // Engine cũng kẹp vùng nguồn vào texture, nên cỡ theo phần còn lại để ảnh không bị giãn.
        let (width, height) = self.region.map_or((self.width, self.height), |region| {
            (
                region.width.min(self.width.saturating_sub(region.x)),
                region.height.min(self.height.saturating_sub(region.y)),
            )
        });
        if width == 0 || height == 0 || !(self.density.is_finite() && self.density > 0.0) {
            return zero;
        }
        let width = width as f32 / self.density;
        let height = height as f32 / self.density;
        if !(width.is_finite() && height.is_finite()) {
            return zero;
        }
        let shrink = (MAX_DIMENSION / width.max(height)).min(1.0);
        Size::new(width * shrink, height * shrink)
    }
}

/// Experimental: Cách đặt ảnh vào vùng nội dung khi tỉ lệ hoặc cỡ của hai bên khác nhau.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ImageFit {
    /// Giữ tỉ lệ, vừa trong vùng, căn giữa.
    #[default]
    Contain,
    /// Giữ tỉ lệ, phủ kín vùng, căn giữa; phần thừa bị cắt.
    Cover,
    /// Lấp đầy vùng, chấp nhận méo.
    Fill,
    /// Đúng cỡ tự nhiên, căn giữa.
    None,
}

/// Experimental: Mô tả một phần tử ảnh; dựng phần tử bằng [`Element::image`].
///
/// Cỡ tự nhiên (dp) là `pixel / density`. Một trục đã định (`Fixed`, hay `Fill` theo chiều ngang) và trục kia `Hug`
/// thì trục kia theo tỉ lệ ảnh; `Fill` chiều dọc với rộng `Hug` thì rộng giữ cỡ tự nhiên. `min`/`max` thắng tỉ lệ;
/// khi cả hai trục `Hug`, cao bị `max` kẹp thì rộng co theo. `Align::Stretch` không giãn ảnh `Hug`. Ô của `split_pane`
/// luôn đầy trục phụ, nên ảnh đặt thẳng làm ô bị giãn khung (ảnh vẫn đúng tỉ lệ nhờ `fit`). Ảnh không nhận focus và
/// không xử lý input.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Image {
    pub(crate) source: ImageSource,
    pub(crate) fit: ImageFit,
    pub(crate) sampling: ImageSampling,
    pub(crate) opacity: f32,
    pub(crate) label: Option<String>,
}

impl Image {
    /// Experimental: Ảnh từ `source`, `Contain`, độ đục 1, không nhãn.
    pub fn new(source: ImageSource) -> Self {
        Self {
            source,
            fit: ImageFit::default(),
            sampling: ImageSampling::default(),
            opacity: 1.0,
            label: None,
        }
    }

    /// Experimental: Cách đặt ảnh vào vùng nội dung.
    #[must_use]
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    /// Experimental: Cách lấy mẫu khi ảnh bị phóng hay thu. Mặc định `Linear`; `Nearest` giữ cạnh pixel (pixel art).
    #[must_use]
    pub fn sampling(mut self, sampling: ImageSampling) -> Self {
        self.sampling = sampling;
        self
    }

    /// Experimental: Độ đục của ảnh, kẹp vào `[0, 1]` khi vẽ (NaN thành 0). Không áp cho nền `surface`.
    #[must_use]
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }

    /// Experimental: Tên của ảnh cho test và lớp trợ năng sau này; không được vẽ.
    #[must_use]
    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Phần tử ảnh (lá), mặc định `Hug × Hug`. Xem [`Image`].
    pub fn image(image: Image) -> Self {
        Self::new(ElementKind::Image(image))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn natural_size_is_pixels_over_density_and_zero_when_invalid() {
        let source = ImageSource::placeholder(200, 100);
        assert_eq!(source.natural_size(), Size::new(200.0, 100.0));
        assert_eq!(
            source.clone().density(2.0).natural_size(),
            Size::new(100.0, 50.0)
        );
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY, f32::MIN_POSITIVE / 1e6] {
            assert_eq!(
                source.clone().density(bad).natural_size(),
                Size::new(0.0, 0.0),
                "density {bad}"
            );
        }
        for empty in [(0, 100), (200, 0)] {
            let size = ImageSource::placeholder(empty.0, empty.1).natural_size();
            assert_eq!(size, Size::new(0.0, 0.0));
        }
    }

    #[test]
    fn a_huge_natural_size_is_shrunk_with_its_aspect_ratio() {
        let size = ImageSource::placeholder(400, 100)
            .density(1e-6)
            .natural_size();
        assert_eq!(size.width, MAX_DIMENSION);
        assert!((size.height - MAX_DIMENSION / 4.0).abs() <= 1.0, "{size:?}");
    }
}
