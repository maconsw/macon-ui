//! Test GPU của phần tử ảnh (U-IMAGE 1b và 2): layout + `paint` của macon-ui vẽ bằng bộ vẽ phần mềm của engine, và vòng đời
//! texture qua `UiCx` trên vòng `headless` thật. Mọi test tên `offscreen_*` cần adapter; thiếu thì in `SKIPPED` (với
//! `MACON_REQUIRE_GPU` là lỗi).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use macon_ui::app::{UiApp, UiCx};
use macon_ui::components::{Element, SurfaceRole};
use macon_ui::engine::Error;
use macon_ui::engine::display_list::{DisplayList, ImageSampling, Primitive};
use macon_ui::engine::geometry::{Color, Size};
use macon_ui::engine::graphics::image::DecodedImage;
use macon_ui::engine::graphics::texture::{
    PixelRegion, TextureFailure, TextureHandle, TextureStatus,
};
use macon_ui::engine::headless::{self, HeadlessConfig, HeadlessRunner, InputScript, TimeMode};
use macon_ui::engine::offscreen::{Image as Frame, OffscreenConfig, OffscreenRenderer};
use macon_ui::engine::platform::{App, Context, PlatformEvent};
use macon_ui::layouts::{FixedAdvanceMeasure, Insets, LayoutInput, Length, layout};
use macon_ui::paint::{PaintInput, paint};
use macon_ui::runtime::{EventFlow, Ui, UiRuntime};
use macon_ui::testing::{assert_golden, dump_display_list};
use macon_ui::themes::Theme;
use macon_ui::widgets::image::{Image, ImageFit, ImageSource};

#[allow(dead_code)]
#[path = "../examples/image.rs"]
mod example;

type El = Element<()>;

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];

fn skip(reason: &str) {
    assert!(
        std::env::var_os("MACON_REQUIRE_GPU").is_none(),
        "MACON_REQUIRE_GPU đã đặt nhưng không có adapter GPU: {reason}"
    );
    eprintln!("SKIPPED: không có adapter GPU ({reason})");
}

fn renderer() -> Option<OffscreenRenderer> {
    match OffscreenRenderer::new(OffscreenConfig::new().with_prefer_software(true)) {
        Ok(renderer) => Some(renderer),
        Err(Error::NoAdapter(reason)) => {
            skip(&reason);
            None
        }
        Err(other) => panic!("OffscreenRenderer::new: {other}"),
    }
}

fn solid(width: u32, height: u32, texel: [u8; 4]) -> DecodedImage {
    let texels = width as usize * height as usize;
    DecodedImage::from_rgba8(width, height, texel.repeat(texels)).expect("image")
}

fn list_of(root: &El, viewport: Size, scale: f32) -> DisplayList {
    let theme = Theme::dark();
    let mut runtime = UiRuntime::new();
    runtime.reconcile(root).expect("reconcile");
    let input = LayoutInput::new(viewport, scale, &theme);
    let tree = layout(root, &input, &mut FixedAdvanceMeasure::default(), &runtime).expect("layout");
    paint(root, &tree, &runtime, &PaintInput::new(&theme, scale)).expect("paint")
}

const VIEW: Size = Size::new(64.0, 64.0);

fn draw(r: &mut OffscreenRenderer, root: &El, scale: f32) -> Frame {
    r.render(&list_of(root, VIEW, scale), VIEW, scale, Color::BLACK, None)
        .expect("khung phải Ok")
}

/// `child` cách mép trái `left`, mép trên `top` (dp).
fn at(left: f32, top: f32, child: El) -> El {
    El::column(vec![child])
        .padding(Insets::new(top, 0.0, 0.0, left))
        .fill()
}

/// Hình chữ nhật pixel `[x0, x1) × [y0, y1)` có màu `color`, mọi pixel khác như `empty` (cùng cây, không ảnh).
fn assert_only(frame: &Frame, empty: &Frame, area: [u32; 4], color: [u8; 4]) {
    let [x0, y0, x1, y1] = area;
    for y in 0..frame.height {
        for x in 0..frame.width {
            let inside = (x0..x1).contains(&x) && (y0..y1).contains(&y);
            let want = if inside { color } else { empty.pixel(x, y) };
            assert_eq!(frame.pixel(x, y), want, "({x}, {y})");
        }
    }
}

/// Ảnh 1:1 (`density` bằng tỉ lệ màn hình) khớp từng texel ở mọi vị trí: đích dư 1 pixel sẽ làm nhoè cả ảnh.
#[test]
fn offscreen_a_one_to_one_image_matches_every_texel() {
    let Some(mut r) = renderer() else { return };
    let (w, h) = (33u32, 21u32);
    let texel = |x: u32, y: u32| [(x * 7) as u8, (y * 11) as u8, ((x ^ y) * 4) as u8, 255];
    let rgba = (0..h)
        .flat_map(|y| (0..w).flat_map(move |x| texel(x, y)))
        .collect();
    let pixels = DecodedImage::from_rgba8(w, h, rgba).expect("image");
    let texture = r.create_texture(&pixels).expect("texture");
    for scale in [1.0f32, 1.25, 1.5, 1.75, 2.0] {
        for step in 0..12u32 {
            let (left, top) = (step as f32, (step * 2 % 13) as f32);
            let source = ImageSource::new(texture, w, h).density(scale);
            let frame = draw(&mut r, &at(left, top, El::image(Image::new(source))), scale);
            let (x0, y0) = ((left * scale).round() as u32, (top * scale).round() as u32);
            for y in 0..h {
                for x in 0..w {
                    let (got, want) = (frame.pixel(x0 + x, y0 + y), texel(x, y));
                    assert!(
                        got.iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 1),
                        "@{scale} tại ({left}, {top}), texel ({x}, {y}): có {got:?}, cần {want:?}"
                    );
                }
            }
        }
    }
}

/// `Cover` và `None` lớn hơn khung nhưng không tràn ra ngoài khung, ở mọi tỉ lệ.
#[test]
fn offscreen_an_oversized_image_stays_inside_its_frame() {
    let Some(mut r) = renderer() else { return };
    let texture = r.create_texture(&solid(60, 30, RED)).expect("texture");
    for scale in [1.0f32, 1.25, 1.5, 1.75] {
        for fit in [ImageFit::Cover, ImageFit::None] {
            for left in 3..9u8 {
                let left = f32::from(left);
                let of = |source| {
                    let image = El::image(Image::new(source).fit(fit))
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0));
                    at(left, left, image)
                };
                let empty = draw(&mut r, &of(ImageSource::placeholder(60, 30)), scale);
                let frame = draw(&mut r, &of(ImageSource::new(texture, 60, 30)), scale);
                let px = |v: f32| (v * scale).round() as u32;
                let (from, to) = (px(left), px(left + 20.0));
                assert_only(&frame, &empty, [from, from, to, to], RED);
            }
        }
    }
}

/// `ScrollView` cắt ảnh đúng ở khung của nó, không dư pixel nào, ở mọi tỉ lệ và vị trí.
#[test]
fn offscreen_a_scroll_view_cuts_the_image() {
    let Some(mut r) = renderer() else { return };
    let texture = r.create_texture(&solid(20, 60, RED)).expect("texture");
    for scale in [1.0f32, 1.25, 1.5, 1.75] {
        for fit in [ImageFit::Fill, ImageFit::Cover] {
            for step in 1..16u8 {
                let top = f32::from(step);
                // Ảnh hẹp hơn khung cuộn để không nằm dưới thanh cuộn.
                let of = |source| {
                    let image = El::image(Image::new(source).fit(fit))
                        .width(Length::Fixed(16.0))
                        .height(Length::Fixed(60.0));
                    let scroll = El::scroll_view(vec![image])
                        .width(Length::Fixed(40.0))
                        .height(Length::Fixed(24.0));
                    at(8.0, top, scroll)
                };
                let empty = draw(&mut r, &of(ImageSource::placeholder(20, 60)), scale);
                let frame = draw(&mut r, &of(ImageSource::new(texture, 20, 60)), scale);
                let px = |v: f32| (v * scale).round() as u32;
                let area = [px(8.0), px(top), px(24.0), px(top + 24.0)];
                assert_only(&frame, &empty, area, RED);
            }
        }
    }
}

/// `region` chọn một sprite của atlas.
#[test]
fn offscreen_a_region_shows_only_its_sprite() {
    let Some(mut r) = renderer() else { return };
    let rgba = (0..16 * 8)
        .flat_map(|i| if i % 16 < 8 { RED } else { BLUE })
        .collect();
    let atlas = DecodedImage::from_rgba8(16, 8, rgba).expect("atlas");
    let texture = r.create_texture(&atlas).expect("texture");
    let sprite = PixelRegion {
        x: 8,
        y: 0,
        width: 8,
        height: 8,
    };
    let of = |source: ImageSource| at(4.0, 4.0, El::image(Image::new(source.region(sprite))));
    let empty = draw(&mut r, &of(ImageSource::placeholder(16, 8)), 1.0);
    let frame = draw(&mut r, &of(ImageSource::new(texture, 16, 8)), 1.0);
    assert_only(&frame, &empty, [4, 4, 12, 12], BLUE);
}

/// Các ảnh trong `list` (kể cả trong nhóm clip): (cách lấy mẫu, độ đục).
fn images(list: &DisplayList) -> Vec<(ImageSampling, f32)> {
    let mut found = Vec::new();
    for primitive in list.iter() {
        match primitive {
            Primitive::Image(image) => found.push((image.sampling, image.opacity)),
            Primitive::Clip(group) => found.extend(images(group.content())),
            _ => {}
        }
    }
    found
}

/// `disabled` nhân độ đục như chữ; `opacity` ngoài khoảng bị kẹp; `sampling` tới engine.
#[test]
fn offscreen_opacity_disabled_and_sampling_reach_the_engine() {
    let Some(mut r) = renderer() else { return };
    let texture = r.create_texture(&solid(8, 8, RED)).expect("texture");
    let image = || Image::new(ImageSource::new(texture, 8, 8));
    let seen = |image: Image, disabled: bool| {
        images(&list_of(
            &at(4.0, 4.0, El::image(image).disabled(disabled)),
            VIEW,
            1.0,
        ))
    };
    let faded = Theme::dark().colors.state_layers.disabled;
    let linear = ImageSampling::Linear;
    assert_eq!(seen(image(), false), [(linear, 1.0)]);
    assert_eq!(seen(image().opacity(0.5), false), [(linear, 0.5)]);
    assert_eq!(seen(image().opacity(0.5), true), [(linear, 0.5 * faded)]);
    assert_eq!(seen(image().opacity(7.0), true), [(linear, faded)]);
    let nearest = ImageSampling::Nearest;
    assert_eq!(seen(image().sampling(nearest), false), [(nearest, 1.0)]);
    // Trong suốt hẳn: thấy nền.
    let of = |image: Image| at(4.0, 4.0, El::image(image).surface(SurfaceRole::Primary));
    let empty = draw(&mut r, &of(Image::new(ImageSource::placeholder(8, 8))), 1.0);
    let clear = draw(&mut r, &of(image().opacity(0.0)), 1.0);
    assert_eq!(clear, empty);
}

/// Texture đã huỷ: khung vẫn `Ok`, thấy nền của phần tử, engine đếm một ảnh bị bỏ.
#[test]
fn offscreen_a_destroyed_texture_shows_the_surface() {
    let Some(mut r) = renderer() else { return };
    let texture = r.create_texture(&solid(16, 16, RED)).expect("texture");
    let of = |source| {
        let image = El::image(Image::new(source)).surface(SurfaceRole::Primary);
        at(8.0, 8.0, image)
    };
    let empty = draw(&mut r, &of(ImageSource::placeholder(16, 16)), 1.0);
    let root = of(ImageSource::new(texture, 16, 16));
    assert_only(&draw(&mut r, &root, 1.0), &empty, [8, 8, 24, 24], RED);
    r.destroy_texture(texture).expect("destroy");
    let before = r.resource_stats().diagnostics.images_skipped;
    assert_eq!(draw(&mut r, &root, 1.0), empty);
    assert_eq!(r.resource_stats().diagnostics.images_skipped, before + 1);
}

/// Golden văn bản: bốn cách đặt, một vùng nguồn và một ảnh mờ, ở 125 %.
#[test]
fn offscreen_golden_of_every_fit() {
    let Some(mut r) = renderer() else { return };
    let texture = r.create_texture(&solid(40, 20, RED)).expect("texture");
    let source = || ImageSource::new(texture, 40, 20);
    let framed = |image: Image| {
        El::image(image)
            .width(Length::Fixed(30.0))
            .height(Length::Fixed(30.0))
            .surface(SurfaceRole::SurfaceVariant)
    };
    let sprite = PixelRegion {
        x: 10,
        y: 0,
        width: 10,
        height: 20,
    };
    let root = El::row(vec![
        framed(Image::new(source())),
        framed(Image::new(source()).fit(ImageFit::Cover)),
        framed(Image::new(source()).fit(ImageFit::Fill)),
        framed(Image::new(source()).fit(ImageFit::None)),
        framed(Image::new(source().region(sprite)).sampling(ImageSampling::Nearest)),
        framed(Image::new(source()).opacity(0.5)).disabled(true),
    ])
    .gap(3.0)
    .padding(Insets::all(5.0));
    let list = list_of(&root, Size::new(220.0, 40.0), 1.25);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/image/fits.txt");
    assert_golden(path, &dump_display_list(&list));
}

// ---------------------------------------------------------------------------------------------
// Vòng đời texture qua `UiCx`, trên vòng headless thật
// ---------------------------------------------------------------------------------------------

/// Ảnh trái cập nhật rồi huỷ qua tay cầm; ảnh phải giữ nguyên.
struct Lifecycle {
    left: Option<TextureHandle>,
    right: Option<ImageSource>,
    step: u32,
    log: Arc<Mutex<Vec<String>>>,
}

impl Lifecycle {
    fn note(&self, line: impl Into<String>) {
        self.log.lock().expect("log").push(line.into());
    }

    fn next(&self, cx: &mut UiCx<'_>) {
        cx.request_redraw();
        cx.set_timer_after(Duration::from_millis(50))
            .expect("timer");
    }
}

impl Ui for Lifecycle {
    type Msg = ();

    fn update(&mut self, (): ()) {}

    fn view(&self) -> El {
        let left = self.left.map_or_else(
            || ImageSource::placeholder(8, 8),
            |t| ImageSource::new(t, 8, 8),
        );
        let right = self.right.clone();
        let right = right.unwrap_or_else(|| ImageSource::placeholder(8, 8));
        El::row(vec![
            El::image(Image::new(left)),
            El::image(Image::new(right)),
        ])
    }

    fn on_platform_event(&mut self, event: &PlatformEvent, cx: &mut UiCx<'_>) -> EventFlow {
        match event {
            PlatformEvent::Resized { .. } => {
                let texture = match cx.create_texture(&solid(8, 8, RED)) {
                    Ok(texture) => texture,
                    Err(e) => {
                        self.note(format!("create: {e:?}"));
                        cx.exit();
                        return EventFlow::Continue;
                    }
                };
                self.left = Some(texture);
                let other = cx.create_texture(&solid(8, 8, BLUE)).expect("create");
                self.right = Some(ImageSource::new(other, 8, 8));
                assert!(cx.max_texture_dimension().is_some_and(|max| max >= 8));
                self.next(cx);
            }
            PlatformEvent::TextureStatus { texture, status } => {
                assert_eq!(*status, TextureStatus::Ready);
                let which = if Some(*texture) == self.left {
                    "trái"
                } else {
                    "phải"
                };
                self.note(format!("ready {which}"));
            }
            PlatformEvent::Timer(_) => {
                let texture = self.left.expect("texture");
                self.step += 1;
                match self.step {
                    1 => {
                        let pixels = solid(8, 8, GREEN);
                        cx.update_texture(texture, (0, 0), &pixels).expect("update");
                        self.next(cx);
                    }
                    2 => {
                        cx.destroy_texture(texture).expect("destroy");
                        let gone = cx.update_texture(texture, (0, 0), &solid(8, 8, GREEN));
                        assert!(matches!(gone, Err(Error::InvalidHandle(_))), "{gone:?}");
                        self.next(cx);
                    }
                    _ => cx.exit(),
                }
            }
            _ => {}
        }
        EventFlow::Continue
    }
}

fn headless_config(size: Size) -> HeadlessConfig {
    HeadlessConfig::new(size).with_prefer_software(true)
}

/// Tạo, `TextureStatus`, cập nhật cùng tay cầm (cây `view` không đổi) và huỷ đều đi qua `UiCx` tới bộ vẽ thật.
#[test]
fn offscreen_textures_live_and_die_through_the_ui_context() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let app = Lifecycle {
        left: None,
        right: None,
        step: 0,
        log: Arc::clone(&log),
    };
    let config = headless_config(Size::new(32.0, 16.0))
        .with_time(TimeMode::Virtual)
        .with_duration(Some(Duration::from_secs(1)));
    let mut colors: Vec<([u8; 4], [u8; 4])> = Vec::new();
    let mut background = None;
    let run = headless::run(config, UiApp::new(app), |frame| {
        background = Some(frame.pixel(24, 12));
        colors.push((frame.pixel(4, 4), frame.pixel(12, 4)));
    });
    run.expect("headless");
    let log = log.lock().expect("log").clone();
    if let Some(reason) = log.iter().find(|l| l.contains("NoAdapter")) {
        return skip(reason);
    }
    colors.dedup();
    let background = background.expect("có khung");
    assert_eq!(colors, [(RED, BLUE), (GREEN, BLUE), (background, BLUE)]);
    // Thứ tự giữa hai texture trong một lượt không phải hợp đồng của engine.
    let mut log = log;
    log.sort();
    assert_eq!(log, ["ready phải", "ready trái", "ready trái"]);
}

/// Chạy ví dụ tới khi ảnh đã được GPU xác nhận hay báo lỗi và có một khung sau đó.
struct UntilReady {
    app: UiApp<example::ImageApp>,
    outcome: Arc<Mutex<Option<example::Picture>>>,
}

impl App for UntilReady {
    fn event(&mut self, event: PlatformEvent, ctx: &mut Context) {
        let drew = matches!(event, PlatformEvent::RedrawRequested);
        self.app.handle(event, ctx);
        let picture = self.app.app().picture();
        let done = match picture {
            example::Picture::Loading => false,
            example::Picture::Shown { ready, .. } => *ready,
            example::Picture::Failed(_) => true,
        };
        if done && drew {
            *self.outcome.lock().expect("outcome") = Some(picture.clone());
            ctx.exit();
        }
    }
}

/// Chạy ví dụ `image` trên vòng headless thật; trả trạng thái cuối và khung cuối, `None` khi không có adapter.
/// `failure`: engine làm hỏng lần tạo texture đầu của ví dụ với lý do này và tự phát `TextureStatus::Failed`.
fn run_example(failure: Option<TextureFailure>) -> Option<(example::Picture, Frame)> {
    let outcome = Arc::new(Mutex::new(None));
    let app = UntilReady {
        app: UiApp::new(example::ImageApp::new(None)),
        outcome: Arc::clone(&outcome),
    };
    let config = headless_config(Size::new(640.0, 420.0))
        .with_time(TimeMode::Real)
        .with_duration(Some(Duration::from_secs(30)));
    let mut script = InputScript::new();
    if let Some(failure) = failure {
        script = script
            .with_texture_failure(Duration::ZERO, failure)
            .expect("kịch bản");
    }
    let mut last = None;
    let runner = HeadlessRunner::new(config).with_script(script);
    match runner.run(app, |frame| last = Some(frame.clone())) {
        Ok(()) => {}
        Err(Error::NoAdapter(reason)) => {
            skip(&reason);
            return None;
        }
        Err(e) => panic!("{e}"),
    }
    let outcome = outcome.lock().expect("outcome").clone();
    Some((
        outcome.expect("có trạng thái cuối"),
        last.expect("có khung"),
    ))
}

/// Số pixel của dải màu ví dụ trên một hàng của khung: kênh lam của nó là 160 ở mọi nơi ngoài lưới; nền thì không.
fn picture_pixels(frame: &Frame) -> usize {
    (100..300)
        .filter(|x| frame.pixel(*x, 180)[2].abs_diff(160) <= 2)
        .count()
}

/// Ví dụ `image` trên vòng headless thật: luồng nền giải mã, `Woken`, tạo texture, `Ready`, ảnh hiện ra.
#[test]
fn offscreen_the_example_loads_on_a_thread_and_shows_the_image() {
    let Some((outcome, frame)) = run_example(None) else {
        return;
    };
    assert!(
        matches!(outcome, example::Picture::Shown { ready: true, .. }),
        "{outcome:?}"
    );
    let shown = picture_pixels(&frame);
    assert!(shown > 100, "chỉ {shown} pixel của ảnh trên một hàng");
}

/// `TextureStatus::Failed` do chính engine phát cho texture ví dụ đang hiện: ví dụ sang trạng thái lỗi và khung bỏ ảnh.
#[test]
fn offscreen_a_failed_upload_shows_the_failure_state() {
    for (failure, shown) in [
        (TextureFailure::Validation, "GPU báo lỗi Validation"),
        (TextureFailure::OutOfMemory, "GPU báo lỗi OutOfMemory"),
    ] {
        let Some((outcome, frame)) = run_example(Some(failure)) else {
            return;
        };
        assert!(
            matches!(&outcome, example::Picture::Failed(why) if why == shown),
            "{outcome:?}"
        );
        assert_eq!(picture_pixels(&frame), 0, "{shown}");
    }
}

/// Ảnh có bán kính, và ảnh trong thẻ `clip_children`: góc trong suốt tới nền, giữa và cạnh vẫn là ảnh.
#[test]
fn offscreen_a_radius_rounds_the_picture() {
    let Some(mut r) = renderer() else { return };
    let texture = r.create_texture(&solid(40, 40, RED)).expect("texture");
    let image = |source| El::image(Image::new(source));
    let rounded = |source| at(8.0, 8.0, image(source).radius(20.0));
    let card = |source| {
        let card = El::column(vec![image(source)])
            .radius(20.0)
            .clip_children(true);
        at(8.0, 8.0, card)
    };
    let builds: [&dyn Fn(ImageSource) -> El; 2] = [&rounded, &card];
    for build in builds {
        for scale in [1.0f32, 1.5] {
            let empty = draw(&mut r, &build(ImageSource::placeholder(40, 40)), scale);
            let frame = draw(&mut r, &build(ImageSource::new(texture, 40, 40)), scale);
            let px = |v: f32| (v * scale).round() as u32;
            for (x, y) in [(9.0, 9.0), (46.0, 9.0), (9.0, 46.0), (46.0, 46.0)] {
                let (x, y) = (px(x), px(y));
                assert_eq!(frame.pixel(x, y), empty.pixel(x, y), "góc ({x}, {y})");
            }
            for (x, y) in [(28.0, 28.0), (28.0, 10.0), (10.0, 28.0), (45.0, 28.0)] {
                assert_eq!(frame.pixel(px(x), px(y)), RED, "({x}, {y}) @{scale}");
            }
        }
    }
}
