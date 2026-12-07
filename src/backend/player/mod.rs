//! Playback lifecycle: stream, decode thread, reconnection and sink controls.

pub mod decoder;
pub mod eq;
pub mod stream;
pub mod types;

use rodio::{OutputStream, Sink};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;
use tracing::{error, info, warn};

use crate::backend::error::AppError;
use crate::backend::events::{self, PlaybackContext};
use types::PlaybackStatus;

const CHANNEL_BOUND: usize = 8;
const MAX_RETRIES: u32 = 10;
const MAX_BACKOFF_SECS: u64 = 30;

/// Dropping this tears down the whole pipeline.
pub struct PlayerHandle {
    pub sink: Arc<Sink>,
    pub shutdown: Arc<AtomicBool>,
    stream_task: JoinHandle<()>,
    decode_thread: Option<std::thread::JoinHandle<()>>,
}

impl PlayerHandle {
    pub fn stop(mut self) {
        info!("Stopping player");
        self.shutdown.store(true, Ordering::Relaxed);
        self.sink.stop();
        self.stream_task.abort();
        if let Some(_handle) = self.decode_thread.take() {
            // No join, so the tokio executor never blocks; the thread exits on its own.
        }
    }
}

pub async fn start(
    play_url: String,
    original_url: String,
    volume: f32,
    context: PlaybackContext,
    emit_events: bool,
    #[cfg(not(target_os = "macos"))] output_device: Option<String>,
    #[cfg(target_os = "macos")] _output_device: Option<String>,
    skip_ads: bool,
) -> Result<PlayerHandle, AppError> {
    let shutdown = Arc::new(AtomicBool::new(false));

    let (audio_tx, audio_rx) = mpsc::sync_channel::<types::PlayerMessage>(CHANNEL_BOUND);

    // OutputStream is !Send, so it lives on its own thread.
    let (sink_tx, sink_rx) = tokio::sync::oneshot::channel::<Result<Arc<Sink>, String>>();

    let shutdown_dec = Arc::clone(&shutdown);
    let context_dec = context.clone();

    let decode_thread = std::thread::Builder::new()
        .name("radio-decode".into())
        .spawn(move || {
            let (_output_stream, stream_handle) = {
                #[cfg(not(target_os = "macos"))]
                {
                    use rodio::cpal::traits::{DeviceTrait, HostTrait};
                    let mut selected = None;
                    if let Some(dev_name) = output_device.as_deref() {
                        'outer: for host_id in rodio::cpal::available_hosts() {
                            if let Ok(host) = rodio::cpal::host_from_id(host_id) {
                                if let Ok(devices) = host.output_devices() {
                                    for d in devices {
                                        if let Ok(name) = d.name() {
                                            if name == dev_name {
                                                selected = Some(d);
                                                break 'outer;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if selected.is_none() {
                            tracing::warn!(
                                "Device '{}' not found, falling back to default",
                                dev_name
                            );
                        }
                    }
                    match selected {
                        Some(ref device) => rodio::OutputStream::try_from_device(device)
                            .unwrap_or_else(|e| {
                                tracing::error!(
                                    "Custom audio output error: {}, falling back to default",
                                    e
                                );
                                OutputStream::try_default().expect("no audio output device")
                            }),
                        None => match OutputStream::try_default() {
                            Ok(v) => v,
                            Err(e) => {
                                let _ = sink_tx.send(Err(format!("Audio output error: {}", e)));
                                return;
                            }
                        },
                    }
                }

                #[cfg(target_os = "macos")]
                match OutputStream::try_default() {
                    Ok(v) => v,
                    Err(e) => {
                        let _ = sink_tx.send(Err(format!("Audio output error: {}", e)));
                        return;
                    }
                }
            };

            let sink = match Sink::try_new(&stream_handle) {
                Ok(s) => Arc::new(s),
                Err(e) => {
                    let _ = sink_tx.send(Err(format!("Sink creation error: {}", e)));
                    return;
                }
            };

            let _ = sink_tx.send(Ok(Arc::clone(&sink)));

            decoder::run_decode_loop(audio_rx, sink, shutdown_dec, context_dec, emit_events);

            info!("Decode thread exited");
        })
        .map_err(|e| AppError::AudioOutput(format!("Thread spawn failed: {}", e)))?;

    let sink = sink_rx
        .await
        .map_err(|_| AppError::AudioOutput("Decode thread exited before creating sink".into()))?
        .map_err(AppError::AudioOutput)?;

    sink.set_volume(volume);

    let shutdown_stream = Arc::clone(&shutdown);
    let context_stream = context.clone();
    let play_url_clone = play_url.clone();
    let original_url_clone = original_url.clone();

    let stream_task = tokio::spawn(async move {
        run_stream_with_reconnect(
            play_url_clone,
            original_url_clone,
            audio_tx,
            shutdown_stream,
            context_stream,
            emit_events,
            skip_ads,
        )
        .await;
    });

    if emit_events {
        events::emit_status(&context, PlaybackStatus::Connecting);
    }

    Ok(PlayerHandle {
        sink,
        shutdown,
        stream_task,
        decode_thread: Some(decode_thread),
    })
}

async fn run_stream_with_reconnect(
    play_url: String,
    original_url: String,
    audio_tx: mpsc::SyncSender<types::PlayerMessage>,
    shutdown: Arc<AtomicBool>,
    context: PlaybackContext,
    emit_events: bool,
    skip_ads: bool,
) {
    let mut retry_count: u32 = 0;

    loop {
        if shutdown.load(Ordering::Relaxed) {
            break;
        }

        // Prefer the cached session URL over the requested one.
        let current_stream_url = if let Some(cache) = &context.hls_session_cache {
            let cache = cache.lock().unwrap();
            cache
                .get(&original_url)
                .cloned()
                .unwrap_or(play_url.clone())
        } else {
            play_url.clone()
        };

        let config = stream::StreamConfig {
            url: current_stream_url.clone(),
            original_url: original_url.clone(),
            audio_tx: audio_tx.clone(),
            shutdown: Arc::clone(&shutdown),
            context: context.clone(),
            emit_events,
            skip_ads,
        };

        match stream::run_stream(&config).await {
            Ok(()) => {
                info!("Stream closed cleanly");
                break;
            }
            Err(e) => {
                if shutdown.load(Ordering::Relaxed) {
                    break;
                }

                // A failed session URL is dropped, back to the master playlist.
                if let Some(cache) = &context.hls_session_cache {
                    let mut cache = cache.lock().unwrap();
                    if let Some(cached) = cache.get(&original_url) {
                        if cached == &current_stream_url {
                            info!(
                                "HLS session URL failed, clearing cache for {}",
                                original_url
                            );
                            cache.remove(&original_url);
                        }
                    }
                }

                retry_count += 1;
                if retry_count > MAX_RETRIES {
                    error!("Max retries ({}) reached. Giving up.", MAX_RETRIES);
                    if emit_events {
                        events::emit_error(
                            &context,
                            &format!("Connection lost after {} retries: {}", MAX_RETRIES, e),
                        );
                        events::emit_status(&context, PlaybackStatus::Stopped);
                    }
                    break;
                }

                let delay_secs = std::cmp::min(
                    1u64 << (retry_count - 1),
                    MAX_BACKOFF_SECS,
                );

                warn!(
                    "Stream error: {}. Reconnecting in {}s (attempt {}/{})",
                    e, delay_secs, retry_count, MAX_RETRIES
                );

                if emit_events {
                    events::emit_status(&context, PlaybackStatus::Reconnecting);
                }
                tokio::time::sleep(Duration::from_secs(delay_secs)).await;

                if shutdown.load(Ordering::Relaxed) {
                    break;
                }

                if emit_events {
                    events::emit_status(&context, PlaybackStatus::Connecting);
                }
            }
        }
    }
}

pub fn audio_devices() -> Vec<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};

    let mut devices = Vec::new();
    let mut seen = std::collections::HashSet::new();

    for host_id in rodio::cpal::available_hosts() {
        if let Ok(host) = rodio::cpal::host_from_id(host_id) {
            if let Ok(output_devices) = host.output_devices() {
                for device in output_devices {
                    if let Ok(name) = device.name() {
                        if seen.insert(name.clone()) {
                            devices.push(name);
                        }
                    }
                }
            }
        }
    }

    devices
}

pub fn default_audio_device() -> Option<String> {
    use rodio::cpal::traits::{DeviceTrait, HostTrait};

    rodio::cpal::default_host()
        .default_output_device()?
        .name()
        .ok()
}
