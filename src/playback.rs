use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use crate::backend::{
    events::{PlaybackContext, PlaybackEvent},
    player::{self, types::PlaybackStatus, PlayerHandle},
};
use tokio::{runtime::Handle, sync::mpsc};

pub enum Command {
    Play {
        session: u64,
        url: String,
        volume: f32,
        device: Option<String>,
        skip_ads: bool,
    },
    Toggle {
        session: u64,
    },
    Stop,
    Volume(f32),
    /// A short listen from the database dialog, beside the main player.
    Preview {
        url: String,
        volume: f32,
        device: Option<String>,
        skip_ads: bool,
        reply: async_channel::Sender<Result<(), String>>,
    },
    PreviewStop,
}

pub type Event = (u64, PlaybackEvent);

pub fn spawn(
    runtime: &Handle,
) -> (
    mpsc::UnboundedSender<Command>,
    async_channel::Receiver<Event>,
) {
    let (commands, mut requests) = mpsc::unbounded_channel();
    let (events, receiver) = async_channel::unbounded();
    runtime.spawn(async move {
        let mut player: Option<PlayerHandle> = None;
        let mut preview: Option<PlayerHandle> = None;
        let cache = Arc::new(Mutex::new(HashMap::new()));
        while let Some(command) = requests.recv().await {
            match command {
                Command::Play {
                    session,
                    url,
                    volume,
                    device,
                    skip_ads,
                } => {
                    for active in [player.take(), preview.take()].into_iter().flatten() {
                        active.stop();
                    }
                    let event_sink = events.clone();
                    let context = PlaybackContext {
                        hls_session_cache: Some(cache.clone()),
                        on_event: Arc::new(move |event| {
                            let _ = event_sink.try_send((session, event));
                        }),
                    };
                    match player::start(
                        url.clone(),
                        url,
                        volume * volume,
                        context,
                        true,
                        device,
                        skip_ads,
                    )
                    .await
                    {
                        Ok(active) => player = Some(active),
                        Err(error) => {
                            let _ =
                                events.try_send((session, PlaybackEvent::Error(error.to_string())));
                            let _ = events.try_send((
                                session,
                                PlaybackEvent::Status(PlaybackStatus::Stopped),
                            ));
                        }
                    }
                }
                Command::Toggle { session } => {
                    if let Some(active) = &player {
                        let status = if active.sink.is_paused() {
                            active.sink.play();
                            PlaybackStatus::Playing
                        } else {
                            active.sink.pause();
                            PlaybackStatus::Paused
                        };
                        let _ = events.try_send((session, PlaybackEvent::Status(status)));
                    }
                }
                Command::Stop => {
                    if let Some(active) = player.take() {
                        active.stop();
                    }
                }
                Command::Preview {
                    url,
                    volume,
                    device,
                    skip_ads,
                    reply,
                } => {
                    if let Some(active) = preview.take() {
                        active.stop();
                    }
                    let context = PlaybackContext {
                        hls_session_cache: Some(cache.clone()),
                        on_event: Arc::new(|_| {}),
                    };
                    let started = player::start(
                        url.clone(),
                        url,
                        volume * volume,
                        context,
                        false,
                        device,
                        skip_ads,
                    )
                    .await;
                    let _ = reply.try_send(match started {
                        Ok(active) => {
                            preview = Some(active);
                            Ok(())
                        }
                        Err(error) => Err(error.to_string()),
                    });
                }
                Command::PreviewStop => {
                    if let Some(active) = preview.take() {
                        active.stop();
                    }
                }
                Command::Volume(volume) => {
                    if let Some(active) = &player {
                        active.sink.set_volume(volume * volume);
                    }
                }
            }
        }
        if let Some(active) = player {
            active.stop();
        }
    });
    (commands, receiver)
}
