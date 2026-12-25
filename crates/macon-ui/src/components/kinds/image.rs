//! Kiểu mô tả của phần tử ảnh (`Image`) và cỡ tự nhiên của nó (U-IMAGE). Phép đặt ảnh và hàm vẽ ở
//! [`crate::widgets::image`].
//!
//! Widget không sở hữu texture: ứng dụng tạo, giữ và huỷ; UI không bao giờ tự huỷ, kể cả khi phần tử rời cây.

use crate::components::{Element, ElementKind};
use crate::engine::display_list::ImageSampling;
use crate::engine::geometry::Size;
use crate::engine::graphics::texture::{PixelRegion, TextureHandle};
use crate::layout_types::MAX_DIMENSION;

/// Experimental: A texture and its size. Does not own the texture.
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
    /// Experimental: Image from a `texture` of `width × height` pixels.
    pub fn new(texture: TextureHandle, width: u32, height: u32) -> Self {
        Self {
            texture: Some(texture),
            ..Self::placeholder(width, height)
        }
    }

    /// Experimental: Placeholder for a `width × height` pixel image with no texture yet: has a size, paints no image.
    pub fn placeholder(width: u32, height: u32) -> Self {
        Self {
            texture: None,
            width,
            height,
            region: None,
            density: 1.0,
        }
    }

    /// Experimental: Uses only the `region` (pixels) of the image, for example a sprite in an atlas. The natural size
    /// follows the region; the part outside the image is cut off, so a region entirely outside has size 0 and paints
    /// nothing.
    #[must_use]
    pub fn region(mut self, region: PixelRegion) -> Self {
        self.region = Some(region);
        self
    }

    /// Experimental: Image pixels per dp (`@2x` image: `2.0`; default `1.0`). A non-finite or ≤ 0 value makes the
    /// natural size 0.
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

/// Experimental: How the image is placed in the content area when the aspect ratios or sizes of the two differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum ImageFit {
    /// Keeps the aspect ratio, fits inside the area, centered.
    #[default]
    Contain,
    /// Keeps the aspect ratio, covers the area, centered; the excess is cut.
    Cover,
    /// Fills the area, accepting distortion.
    Fill,
    /// Exactly the natural size, centered.
    None,
}

/// Experimental: Describes an image element; build the element with [`Element::image`].
///
/// The natural size (dp) is `pixel / density`. With one axis determined (`Fixed`, or `Fill` horizontally) and the other
/// `Hug`, the other follows the image aspect ratio; vertical `Fill` with a `Hug` width keeps the natural width.
/// `min`/`max` win over the ratio; when both axes are `Hug` and the height is clamped by `max`, the width shrinks with
/// it. `Align::Stretch` does not stretch a `Hug` image. A `split_pane` pane always fills the cross axis, so an image
/// placed directly as a pane has its frame stretched (the picture keeps its ratio thanks to `fit`). An image takes no
/// focus and handles no input.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Image {
    pub(crate) source: ImageSource,
    pub(crate) fit: ImageFit,
    pub(crate) sampling: ImageSampling,
    pub(crate) opacity: f32,
}

impl Image {
    /// Experimental: Image from `source`, `Contain`, opacity 1.
    pub fn new(source: ImageSource) -> Self {
        Self {
            source,
            fit: ImageFit::default(),
            sampling: ImageSampling::default(),
            opacity: 1.0,
        }
    }

    /// Experimental: How the image is placed in the content area.
    #[must_use]
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    /// Experimental: Sampling when the image is scaled up or down. Default `Linear`; `Nearest` keeps pixel edges (pixel
    /// art).
    #[must_use]
    pub fn sampling(mut self, sampling: ImageSampling) -> Self {
        self.sampling = sampling;
        self
    }

    /// Experimental: Image opacity, clamped to `[0, 1]` when painted (NaN becomes 0). Not applied to the `surface`
    /// background.
    #[must_use]
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = opacity;
        self
    }
}

impl<Msg> Element<Msg> {
    /// Experimental: Image element (leaf), default `Hug × Hug`. See [`Image`].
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
