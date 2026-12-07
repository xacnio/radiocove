use std::{
    future::Future,
    hash::{Hash, Hasher},
    io::Cursor,
    path::PathBuf,
    pin::Pin,
    sync::{atomic::{AtomicBool, AtomicU32, Ordering}, Arc, Mutex},
    time::Duration,
};

use base64::Engine;
use gpui::{ImageSource, RenderImage, Rgba};
use image::{imageops::FilterType, DynamicImage, Frame, ImageReader, RgbaImage};

use gpui::http_client::{http::HeaderValue, AsyncBody, HttpClient, Method, Request, Response, Url};
use tokio::runtime::Handle;

pub struct ArtworkClient {
    client: reqwest::Client,
    runtime: Handle,
}

pub struct PlayerImage {
    pub tint: Rgba,
    pub backdrop: Arc<RenderImage>,
    /// Still artwork, shown until the first rotated frame arrives.
    pub picture: Arc<RenderImage>,
    /// 11 zoom steps (100-110%), so rounded corners never leak while scaling.
    pub tile: Arc<RenderImage>,
    pub hub: Option<Arc<RenderImage>>,
    pub disc_spinner: Option<Arc<Spinner>>,
    pub hub_spinner: Option<Arc<Spinner>>,
    pub is_cover: bool,
}

impl ArtworkClient {
    pub fn new(runtime: Handle) -> anyhow::Result<Self> {
        let client = reqwest::Client::builder()
            .user_agent("Radiocove")
            .timeout(Duration::from_secs(12))
            .build()?;
        Ok(Self { client, runtime })
    }

    pub async fn read(&self, source: &str) -> Option<Vec<u8>> {
        if let Some((metadata, data)) = source.strip_prefix("data:image/").and_then(|data| data.split_once(',')) {
            return (metadata.ends_with(";base64") && data.len() <= 4 * 1024 * 1024)
                .then(|| base64::engine::general_purpose::STANDARD.decode(data).ok())
                .flatten();
        }
        match artwork_path(source) {
            Some(path) => tokio::task::spawn_blocking(move || {
                (std::fs::metadata(&path).ok()?.len() <= 4 * 1024 * 1024)
                    .then(|| std::fs::read(path).ok())
                    .flatten()
            })
                .await
                .ok()?,
            None if is_remote(source) => fetch(&self.client, source).await.ok(),
            None => None,
        }
    }

    pub async fn player_image(
        &self,
        source: &str,
        station_logo: Option<&str>,
        is_cover: bool,
        motion: bool,
        cancelled: Arc<AtomicBool>,
    ) -> Option<PlayerImage> {
        // The logo is not worth waiting long for.
        let (bytes, hub) = tokio::join!(self.read(source), async {
            match station_logo.filter(|logo| motion && *logo != source) {
                Some(logo) => tokio::time::timeout(Duration::from_millis(2500), self.read(logo))
                    .await
                    .ok()
                    .flatten(),
                None => None,
            }
        });
        let bytes = bytes?;
        tokio::task::spawn_blocking(move || {
            let image = decode(&bytes)?;
            let tint = color_from_image(&image);
            let backdrop = image.resize_to_fill(46, 46, FilterType::Triangle).blur(4.);
            let tile = zoom_frames(&image);
            let spinning = is_cover && motion && !cancelled.load(Ordering::Relaxed);
            let disc_spinner = spinning.then(|| {
                Spinner::new(image.resize_to_fill(SPIN_SOURCE, SPIN_SOURCE, FilterType::Lanczos3).into_rgba8())
            });
            let picture = prepared_image(&image, DISC_SIDE);
            let hub = hub.and_then(|bytes| decode(&bytes));
            let hub_spinner = hub.as_ref().filter(|_| spinning).map(|logo| {
                Spinner::new(logo.resize_to_fill(HUB_SOURCE, HUB_SOURCE, FilterType::Lanczos3).into_rgba8())
            });
            let hub = hub.map(|logo| prepared_image(&logo, HUB_SOURCE));
            Some(PlayerImage {
                tint,
                backdrop: Arc::new(RenderImage::new(bgra_frame(backdrop.into_rgba8()))),
                picture,
                tile,
                hub,
                disc_spinner,
                hub_spinner,
                is_cover,
            })
        })
            .await
            .ok()?
    }
}

impl HttpClient for ArtworkClient {
    fn type_name(&self) -> &'static str {
        "Radiocove artwork client"
    }

    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> Pin<Box<dyn Future<Output = anyhow::Result<Response<AsyncBody>>> + Send>> {
        let client = self.client.clone();
        let request = self.runtime.spawn(async move {
            anyhow::ensure!(
                request.method() == Method::GET,
                "Artwork requests require GET"
            );
            let data = fetch(&client, &request.uri().to_string()).await?;
            Ok(Response::new(data.into()))
        });
        Box::pin(async move { request.await? })
    }
}

fn is_remote(source: &str) -> bool {
    Url::parse(source).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

pub fn image_source(source: &str) -> Option<ImageSource> {
    artwork_path(source)
        .map(ImageSource::from)
        .or_else(|| is_remote(source).then(|| ImageSource::from(source.to_owned())))
}

fn artwork_path(source: &str) -> Option<PathBuf> {
    if is_remote(source) {
        // Same URL-derived file name earlier releases used, so cached covers are reused.
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        source.hash(&mut hash);
        let path = crate::shared::cache_directory()?.join(format!("cover_{}.png", hash.finish()));
        return path.is_file().then_some(path);
    }
    let path = Url::parse(source)
        .ok()
        .and_then(|url| url.to_file_path().ok())
        .unwrap_or_else(|| {
            let path = source.strip_prefix("file://").map_or(source, |path| {
                if cfg!(windows) {
                    path.strip_prefix('/').unwrap_or(path)
                } else {
                    path
                }
            });
            PathBuf::from(path)
        });
    path.is_file().then_some(path)
}

async fn fetch(client: &reqwest::Client, url: &str) -> anyhow::Result<Vec<u8>> {
    const IMAGE_LIMIT: usize = 4 * 1024 * 1024;
    let mut response = client.get(url).send().await?.error_for_status()?;
    let mut data = Vec::new();
    while let Some(chunk) = response.chunk().await? {
        anyhow::ensure!(
            data.len() + chunk.len() <= IMAGE_LIMIT,
            "Artwork exceeds 4 MiB"
        );
        data.extend_from_slice(&chunk);
    }
    Ok(data)
}

pub fn decode(bytes: &[u8]) -> Option<DynamicImage> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(96 * 1024 * 1024);
    reader.limits(limits);
    reader.decode().ok()
}

fn color_from_image(image: &DynamicImage) -> Rgba {
    let image = image.thumbnail(24, 24).into_rgba8();
    let mut total = [0.0; 3];
    let mut weight = 0.0;
    for pixel in image.pixels() {
        let [r, g, b, a] = pixel.0.map(|component| f32::from(component) / 255.);
        if a < 0.3 {
            continue;
        }
        for (channel, value) in total.iter_mut().zip([r, g, b]) {
            *channel += value * value * a;
        }
        weight += a;
    }
    if weight == 0. {
        return Rgba::default();
    }
    let [r, g, b] = total.map(|channel| (channel / weight).sqrt());
    Rgba { r, g, b, a: 1. }
}

fn zoom_frames(image: &DynamicImage) -> Arc<RenderImage> {
    let square = image.resize_to_fill(256, 256, FilterType::Triangle);
    let frames = (0..=10)
        .map(|step| {
            let side = (256. / (1. + step as f32 * 0.01)).round() as u32;
            let offset = (256 - side) / 2;
            let mut frame = square
                .crop_imm(offset, offset, side, side)
                .resize_exact(128, 128, FilterType::Triangle)
                .into_rgba8();
            swap_red_blue(&mut frame);
            Frame::new(frame)
        })
        .collect::<Vec<_>>();
    Arc::new(RenderImage::new(frames))
}

fn bgra_frame(mut image: RgbaImage) -> Vec<Frame> {
    swap_red_blue(&mut image);
    vec![Frame::new(image)]
}

fn swap_red_blue(image: &mut RgbaImage) {
    for pixel in image.pixels_mut() {
        pixel.0.swap(0, 2);
    }
}

const DISC_SIDE: u32 = 256;
const SPIN_SOURCE: u32 = 512;
const HUB_SOURCE: u32 = 192;

fn prepared_image(image: &DynamicImage, side: u32) -> Arc<RenderImage> {
    let mut image = image.resize_to_fill(side, side, FilterType::Lanczos3).into_rgba8();
    swap_red_blue(&mut image);
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}

struct SpinShared {
    angle: AtomicU32,
    side: AtomicU32,
    stop: AtomicBool,
    latest: Mutex<Option<Arc<RenderImage>>>,
}

/// GPUI cannot rotate bitmaps, so a worker renders each angle at the exact shown size.
pub struct Spinner {
    shared: Arc<SpinShared>,
    worker: std::thread::Thread,
}

impl Spinner {
    pub fn new(source: RgbaImage) -> Arc<Self> {
        let shared = Arc::new(SpinShared {
            angle: AtomicU32::new(0f32.to_bits()),
            side: AtomicU32::new(0),
            stop: AtomicBool::new(false),
            latest: Mutex::new(None),
        });
        let worker = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("radiocove-spinner".into())
                .spawn(move || spin_worker(source, shared))
                .expect("spawn spinner thread")
        };
        Arc::new(Self { shared, worker: worker.thread().clone() })
    }

    /// Ask for a frame at `angle` degrees, `side` physical pixels wide.
    pub fn request(&self, angle: f32, side: u32) {
        self.shared.angle.store(angle.to_bits(), Ordering::Relaxed);
        self.shared.side.store(side, Ordering::Relaxed);
        self.worker.unpark();
    }

    /// The newest frame rendered since the last call, if any.
    pub fn take(&self) -> Option<Arc<RenderImage>> {
        self.shared.latest.lock().ok()?.take()
    }
}

impl Drop for Spinner {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        self.worker.unpark();
    }
}

fn spin_worker(source: RgbaImage, shared: Arc<SpinShared>) {
    let mut scaled = source.clone();
    let mut scaled_side = source.width();
    let mut last = (f32::NAN, 0u32);
    while !shared.stop.load(Ordering::Relaxed) {
        let side = shared.side.load(Ordering::Relaxed);
        let angle = f32::from_bits(shared.angle.load(Ordering::Relaxed));
        let gap = ((angle - last.0 + 540.).rem_euclid(360.) - 180.).abs();
        if side == 0 || (side == last.1 && gap < 0.12) {
            std::thread::park_timeout(Duration::from_millis(40));
            continue;
        }
        let started = std::time::Instant::now();
        if side != scaled_side {
            scaled = image::imageops::resize(&source, side, side, FilterType::Lanczos3);
            scaled_side = side;
        }
        let frame = Arc::new(RenderImage::new(vec![Frame::new(rotate(&scaled, angle))]));
        if let Ok(mut latest) = shared.latest.lock() {
            *latest = Some(frame);
        }
        last = (angle, side);
        if let Some(rest) = Duration::from_millis(5).checked_sub(started.elapsed()) {
            std::thread::sleep(rest);
        }
    }
}

fn bilinear(raw: &[u8], side: usize, x: f32, y: f32) -> [f32; 4] {
    let limit = side as f32 - 1.;
    let (x, y) = (x.clamp(0., limit), y.clamp(0., limit));
    let (left, top) = (x as usize, y as usize);
    let (right, bottom) = ((left + 1).min(side - 1), (top + 1).min(side - 1));
    let (u, v) = (x - left as f32, y - top as f32);
    let at = |x: usize, y: usize| (y * side + x) * 4;
    let (a, b, c, d) = (at(left, top), at(right, top), at(left, bottom), at(right, bottom));
    std::array::from_fn(|channel| {
        let upper = raw[a + channel] as f32 * (1. - u) + raw[b + channel] as f32 * u;
        let lower = raw[c + channel] as f32 * (1. - u) + raw[d + channel] as f32 * u;
        upper * (1. - v) + lower * v
    })
}

/// 2x2 supersampled, multithreaded, returns BGRA for GPUI.
fn rotate(source: &RgbaImage, degrees: f32) -> RgbaImage {
    const SUBSAMPLES: [(f32, f32); 4] = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)];
    let side = source.width() as usize;
    let raw = source.as_raw();
    let center = (side as f32 - 1.) / 2.;
    let (sin, cos) = degrees.to_radians().sin_cos();
    let mut out = vec![0u8; side * side * 4];
    let threads = std::thread::available_parallelism().map_or(2, |count| count.get()).clamp(1, 4);
    let rows = side.div_ceil(threads);
    std::thread::scope(|scope| {
        for (band, pixels) in out.chunks_mut(rows * side * 4).enumerate() {
            scope.spawn(move || {
                for (offset, row) in pixels.chunks_exact_mut(side * 4).enumerate() {
                    let y = (band * rows + offset) as f32;
                    for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                        let mut total = [0f32; 4];
                        for (ox, oy) in SUBSAMPLES {
                            let dx = x as f32 + ox - center;
                            let dy = y + oy - center;
                            let color = bilinear(raw, side, cos * dx + sin * dy + center, cos * dy - sin * dx + center);
                            for (sum, value) in total.iter_mut().zip(color) {
                                *sum += value;
                            }
                        }
                        pixel.copy_from_slice(&[
                            (total[2] / 4.).round() as u8,
                            (total[1] / 4.).round() as u8,
                            (total[0] / 4.).round() as u8,
                            (total[3] / 4.).round() as u8,
                        ]);
                    }
                }
            });
        }
    });
    RgbaImage::from_raw(side as u32, side as u32, out).expect("rotated frame has the source size")
}
