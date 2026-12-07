use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

use crate::backend::player::types::{PlaybackStatus, StreamMetadata};

pub enum PlaybackEvent {
    Status(PlaybackStatus),
    Metadata(StreamMetadata),
    Error(String),
}

#[derive(Clone)]
pub struct PlaybackContext {
    pub hls_session_cache: Option<Arc<Mutex<HashMap<String, String>>>>,
    pub on_event: Arc<dyn Fn(PlaybackEvent) + Send + Sync>,
}

pub(crate) fn emit_status(context: &PlaybackContext, status: PlaybackStatus) {
    (context.on_event)(PlaybackEvent::Status(status));
}

pub(crate) fn emit_metadata(context: &PlaybackContext, metadata: StreamMetadata) {
    (context.on_event)(PlaybackEvent::Metadata(metadata));
}

pub(crate) fn emit_error(context: &PlaybackContext, message: &str) {
    (context.on_event)(PlaybackEvent::Error(message.into()));
}
