//! Logo thumbnails in a byte-capped LRU, because GPUI's loader keeps full-size images forever.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, Mutex, OnceLock},
};

use gpui::{ImageSource, RenderImage};
use image::{imageops::FilterType, Frame};
use tokio::runtime::Handle;

use crate::artwork::ArtworkClient;

/// Budget for decoded thumbnails (RGBA bytes).
const BUDGET: usize = 6 * 1024 * 1024;
const BUCKETS: [u32; 5] = [48, 64, 96, 128, 192];

type Key = (String, u32);

enum Slot {
    Ready { image: Arc<RenderImage>, bytes: usize, used: u64 },
    Failed,
}

#[derive(Default)]
struct Inner {
    slots: HashMap<Key, Slot>,
    pending: HashSet<Key>,
    bytes: usize,
    tick: u64,
    evicted: Vec<Arc<RenderImage>>,
}

struct Thumbs {
    inner: Mutex<Inner>,
    runtime: Handle,
    client: Arc<ArtworkClient>,
    changed: async_channel::Sender<()>,
}

static THUMBS: OnceLock<Thumbs> = OnceLock::new();

/// `changed` is signalled when a thumbnail finishes loading.
pub fn init(runtime: Handle, client: Arc<ArtworkClient>, changed: async_channel::Sender<()>) {
    let _ = THUMBS.set(Thumbs {
        inner: Mutex::new(Inner::default()),
        runtime,
        client,
        changed,
    });
}

/// The app's background runtime, for jobs that must not borrow the app state.
pub fn runtime() -> Option<Handle> {
    THUMBS.get().map(|thumbs| thumbs.runtime.clone())
}

pub enum Thumb {
    Ready(ImageSource),
    Loading,
    Missing,
}

fn bucket(side: f32) -> u32 {
    let wanted = (side * 1.5).ceil() as u32;
    BUCKETS
        .iter()
        .copied()
        .find(|bucket| *bucket >= wanted)
        .unwrap_or(*BUCKETS.last().unwrap())
}

/// Starts a background load on a miss.
pub fn get(source: &str, side: f32) -> Thumb {
    let Some(thumbs) = THUMBS.get() else {
        return Thumb::Missing;
    };
    if source.trim().is_empty() {
        return Thumb::Missing;
    }
    let key = (source.to_owned(), bucket(side));
    let mut inner = thumbs.inner.lock().unwrap();
    inner.tick += 1;
    let tick = inner.tick;
    match inner.slots.get_mut(&key) {
        Some(Slot::Ready { image, used, .. }) => {
            *used = tick;
            return Thumb::Ready(ImageSource::Render(image.clone()));
        }
        Some(Slot::Failed) => return Thumb::Missing,
        None => {}
    }
    if inner.pending.insert(key.clone()) {
        let (source, side) = key.clone();
        let client = thumbs.client.clone();
        let changed = thumbs.changed.clone();
        thumbs.runtime.spawn(async move {
            let image = match client.read(&source).await {
                Some(bytes) => tokio::task::spawn_blocking(move || shrink(&bytes, side))
                    .await
                    .ok()
                    .flatten(),
                None => None,
            };
            if let Some(thumbs) = THUMBS.get() {
                let mut inner = thumbs.inner.lock().unwrap();
                inner.pending.remove(&(source.clone(), side));
                inner.tick += 1;
                let used = inner.tick;
                let slot = match image {
                    Some(image) => {
                        let bytes = (side * side * 4) as usize;
                        inner.bytes += bytes;
                        Slot::Ready { image, bytes, used }
                    }
                    None => Slot::Failed,
                };
                inner.slots.insert((source, side), slot);
                evict(&mut inner);
            }
            let _ = changed.try_send(());
        });
    }
    Thumb::Loading
}

fn shrink(bytes: &[u8], side: u32) -> Option<Arc<RenderImage>> {
    let image = crate::artwork::decode(bytes)?;
    let mut rgba = image.resize_to_fill(side, side, FilterType::Triangle).into_rgba8();
    for pixel in rgba.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![Frame::new(rgba)])))
}

fn evict(inner: &mut Inner) {
    while inner.bytes > BUDGET {
        let oldest = inner
            .slots
            .iter()
            .filter_map(|(key, slot)| match slot {
                Slot::Ready { used, .. } => Some((key.clone(), *used)),
                Slot::Failed => None,
            })
            .min_by_key(|(_, used)| *used)
            .map(|(key, _)| key);
        let Some(key) = oldest else { break };
        if let Some(Slot::Ready { image, bytes, .. }) = inner.slots.remove(&key) {
            inner.bytes = inner.bytes.saturating_sub(bytes);
            inner.evicted.push(image);
        }
    }
}

/// The caller must drop these from the GPU atlas.
pub fn take_evicted() -> Vec<Arc<RenderImage>> {
    THUMBS
        .get()
        .map(|thumbs| std::mem::take(&mut thumbs.inner.lock().unwrap().evicted))
        .unwrap_or_default()
}
