//! Ví dụ phần tử ảnh: giải mã ở luồng nền, chỗ giữ sẵn khi đang tải, thông báo khi lỗi, cập nhật và huỷ texture.
//!
//! Chạy: `cargo run -p macon-ui --example image`, hoặc thêm đường dẫn một tệp PNG: `... --example image -- anh.png`.
//! Không có đường dẫn thì ví dụ tự dựng một ảnh 480 × 320 pixel.
//!
//! Đường đi của một ảnh: luồng nền giải mã rồi gửi [`DecodedImage`] qua kênh và gọi `Proxy::wake`; `Woken` tới luồng UI,
//! nơi app tạo texture bằng `cx.create_texture` và xin khung. Kết quả của GPU tới sau bằng `PlatformEvent::TextureStatus`.
//! App sở hữu texture nên app huỷ nó khi thay ảnh. Khung ảnh giữ nguyên cỡ ở cả ba trạng thái, nên giao diện không nhảy.
//! GPU mất rồi có lại (`PlatformEvent::GpuRestored`) thì texture cũ đã chết: app nạp lại ảnh.
//!
//! Thử ở màn hình 125 % hoặc 150 %: đường lưới 1 pixel của ảnh tự dựng phải nét khi chọn cách đặt `None`.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use macon_ui::app::{UiCx, run};
use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::Error;
use macon_ui::engine::geometry::Size;
use macon_ui::engine::graphics::image::{DecodeLimits, DecodedImage, decode_png};
use macon_ui::engine::graphics::texture::{TextureHandle, TextureStatus};
use macon_ui::engine::platform::{PlatformEvent, WindowConfig};
use macon_ui::layouts::{Insets, Length};
use macon_ui::runtime::{EventFlow, Ui};
use macon_ui::widgets::image::{Image, ImageFit, ImageSource};

/// Cỡ ảnh tự dựng (pixel).
const PIXELS: (u32, u32) = (480, 320);
/// Cạnh ô vuông mà nút "Cập nhật" vẽ đè lên ảnh (pixel).
const MARK: u32 = 32;

/// Thông điệp của ví dụ.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// Nạp (lại) ảnh ở luồng nền.
    Load,
    /// Nạp một tệp hỏng, để thấy trạng thái lỗi.
    LoadBroken,
    /// Vẽ một ô vuông đè lên texture đang hiện.
    Update,
    /// Đổi cách đặt ảnh.
    NextFit,
}

/// Trạng thái của ảnh.
#[derive(Debug, Clone, PartialEq)]
pub enum Picture {
    /// Luồng nền đang giải mã.
    Loading,
    /// Đang hiện.
    Shown {
        /// Texture của app; app huỷ nó khi thay ảnh.
        texture: TextureHandle,
        /// Cỡ của nó (pixel).
        size: (u32, u32),
        /// GPU đã xác nhận (`TextureStatus::Ready`).
        ready: bool,
    },
    /// Không giải mã hay không tạo texture được.
    Failed(String),
}

/// App ví dụ.
pub struct ImageApp {
    path: Option<PathBuf>,
    picture: Picture,
    decoded: Option<Receiver<Result<DecodedImage, String>>>,
    fit: ImageFit,
    marks: u32,
    started: bool,
}

/// Dựng ảnh mẫu: dải màu và lưới 1 pixel.
fn sample() -> Result<DecodedImage, Error> {
    let (width, height) = PIXELS;
    let rgba = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .flat_map(|(x, y)| {
            if x % 16 == 0 || y % 16 == 0 {
                [255, 255, 255, 255]
            } else {
                [(x * 255 / width) as u8, (y * 255 / height) as u8, 160, 255]
            }
        })
        .collect();
    DecodedImage::from_rgba8(width, height, rgba)
}

/// Việc của luồng nền: đọc và giải mã.
fn decode(path: Option<PathBuf>, broken: bool) -> Result<DecodedImage, String> {
    if broken {
        return decode_png(b"not a png", &DecodeLimits::default()).map_err(|e| e.to_string());
    }
    match path {
        None => sample().map_err(|e| e.to_string()),
        Some(path) => {
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            decode_png(&bytes, &DecodeLimits::default()).map_err(|e| e.to_string())
        }
    }
}

impl ImageApp {
    /// App hiện tệp PNG `path`, hoặc ảnh mẫu.
    pub fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            picture: Picture::Loading,
            decoded: None,
            fit: ImageFit::Contain,
            marks: 0,
            started: false,
        }
    }

    /// Trạng thái hiện tại.
    pub fn picture(&self) -> &Picture {
        &self.picture
    }

    /// Đổi trạng thái; texture của trạng thái cũ bị huỷ.
    fn set_picture(&mut self, picture: Picture, cx: &mut UiCx<'_>) {
        if let Picture::Shown { texture, .. } = std::mem::replace(&mut self.picture, picture) {
            // Lỗi ở đây chỉ có nghĩa là texture đã chết theo thiết bị GPU.
            let _ = cx.destroy_texture(texture);
        }
        cx.request_redraw();
    }

    fn load(&mut self, broken: bool, cx: &mut UiCx<'_>) {
        self.set_picture(Picture::Loading, cx);
        let (sender, receiver) = channel();
        // Kênh mới thay kênh cũ: lượt nạp trước còn chạy thì kết quả của nó bị bỏ.
        self.decoded = Some(receiver);
        let path = self.path.clone();
        let Some(proxy) = cx.proxy() else {
            // Host không có vòng lặp để đánh thức (test): giải mã ngay.
            let _ = sender.send(decode(path, broken));
            self.take_decoded(cx);
            return;
        };
        std::thread::spawn(move || {
            if sender.send(decode(path, broken)).is_ok() {
                // Lỗi nghĩa là cửa sổ đã đóng.
                let _ = proxy.wake();
            }
        });
    }

    fn take_decoded(&mut self, cx: &mut UiCx<'_>) {
        let Some(result) = self.decoded.as_ref().and_then(|r| r.try_recv().ok()) else {
            return;
        };
        self.decoded = None;
        self.marks = 0;
        let created = result.and_then(|image| {
            let texture = cx.create_texture(&image).map_err(|e| e.to_string())?;
            Ok(Picture::Shown {
                texture,
                size: (image.width(), image.height()),
                ready: false,
            })
        });
        self.set_picture(created.unwrap_or_else(Picture::Failed), cx);
    }

    /// Vẽ ô vuông kế tiếp lên texture. Tay cầm không đổi nên `view` cũng không đổi: chỉ cần xin khung.
    fn mark(&mut self, cx: &mut UiCx<'_>) {
        let Picture::Shown { texture, size, .. } = self.picture else {
            return;
        };
        let (width, height) = (size.0.min(MARK), size.1.min(MARK));
        let at = |side: u32, mark: u32| (self.marks * MARK) % (side - mark + 1);
        let origin = (at(size.0, width), at(size.1, height));
        let texels = width as usize * height as usize;
        let updated = DecodedImage::from_rgba8(width, height, [255, 80, 0, 255].repeat(texels))
            .and_then(|mark| cx.update_texture(texture, origin, &mark));
        match updated {
            Ok(()) => {
                self.marks += 1;
                cx.request_redraw();
            }
            Err(e) => self.set_picture(Picture::Failed(e.to_string()), cx),
        }
    }

    fn status(&self) -> String {
        match &self.picture {
            Picture::Loading => "Đang tải ảnh...".to_owned(),
            Picture::Shown { size, ready, .. } => format!(
                "Ảnh {} × {} pixel, {}, cách đặt {:?}",
                size.0,
                size.1,
                if *ready {
                    "GPU đã xác nhận"
                } else {
                    "đang chờ GPU"
                },
                self.fit
            ),
            Picture::Failed(why) => format!("Không hiện được ảnh: {why}"),
        }
    }
}

impl Ui for ImageApp {
    type Msg = Msg;

    fn update(&mut self, msg: Msg) {
        // Các thông điệp khác cần `cx`: xử lý ở `on_message`.
        if msg == Msg::NextFit {
            self.fit = match self.fit {
                ImageFit::Contain => ImageFit::Cover,
                ImageFit::Cover => ImageFit::Fill,
                ImageFit::Fill => ImageFit::None,
                _ => ImageFit::Contain,
            };
        }
    }

    fn on_message(&mut self, msg: Msg, cx: &mut UiCx<'_>) {
        match msg {
            Msg::Load => self.load(false, cx),
            Msg::LoadBroken => self.load(true, cx),
            Msg::Update => self.mark(cx),
            Msg::NextFit => self.update(msg),
        }
    }

    fn view(&self) -> Element<Msg> {
        let source = match self.picture {
            Picture::Shown { texture, size, .. } => ImageSource::new(texture, size.0, size.1),
            // Không có texture: phần tử vẫn giữ chỗ và chỉ vẽ nền.
            _ => ImageSource::placeholder(PIXELS.0, PIXELS.1),
        };
        let picture = Element::image(Image::new(source).fit(self.fit))
            .with_key("picture")
            .width(Length::Fixed(400.0))
            .height(Length::Fixed(300.0))
            .surface(SurfaceRole::SurfaceVariant);
        let buttons = Element::row(vec![
            Element::button("Nạp lại", Msg::Load).with_key("load"),
            Element::button("Cập nhật", Msg::Update).with_key("update"),
            Element::button("Cách đặt", Msg::NextFit).with_key("fit"),
            Element::button("Nạp tệp hỏng", Msg::LoadBroken).with_key("broken"),
        ])
        .with_key("buttons")
        .gap(8.0);
        Element::column(vec![
            Element::label(self.status()).with_key("status"),
            picture,
            buttons,
        ])
        .gap(12.0)
        .padding(Insets::all(16.0))
        .surface(SurfaceRole::Background)
        .fill()
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Resized { .. } if !self.started => {
                self.started = true;
                self.load(false, cx);
            }
            PlatformEvent::Woken => self.take_decoded(cx),
            // GPU mới: texture cũ đã chết, nạp lại.
            PlatformEvent::GpuRestored => self.load(false, cx),
            PlatformEvent::TextureStatus { texture, status } => {
                let Picture::Shown {
                    texture: shown,
                    ready,
                    ..
                } = &mut self.picture
                else {
                    return EventFlow::Continue;
                };
                if shown != texture {
                    return EventFlow::Continue;
                }
                match status {
                    TextureStatus::Failed(why) => {
                        let why = format!("GPU báo lỗi {why:?}");
                        self.set_picture(Picture::Failed(why), cx);
                    }
                    _ => {
                        *ready = true;
                        cx.request_redraw();
                    }
                }
            }
            _ => {}
        }
        EventFlow::Continue
    }
}

fn main() -> Result<(), Error> {
    run(
        WindowConfig::new("Macon UI: image", Size::new(640.0, 420.0)),
        ImageApp::new(std::env::args_os().nth(1).map(PathBuf::from)),
    )
}
