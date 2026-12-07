//! Discord Rich Presence for the playing station.

use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use serde_json;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use tracing::{error, info, warn};

const DISCORD_APP_ID: &str = "1480236926794465362";

pub struct DiscordRpc {
    version: &'static str,
    client: Arc<Mutex<Option<DiscordIpcClient>>>,
    enabled: Arc<Mutex<bool>>,
}

impl DiscordRpc {
    pub fn new(enabled: bool, version: &'static str) -> Self {
        Self {
            version,
            client: Arc::new(Mutex::new(None)),
            enabled: Arc::new(Mutex::new(enabled)),
        }
    }

    pub fn connect(&self) -> Result<(), String> {
        let enabled = *self.enabled.lock().unwrap();
        if !enabled {
            return Ok(());
        }

        let mut client_guard = self.client.lock().unwrap();

        if let Some(mut old_client) = client_guard.take() {
            let _ = old_client.close();
        }

        let mut client = DiscordIpcClient::new(DISCORD_APP_ID)
            .map_err(|e| format!("Failed to create Discord client: {}", e))?;

        client
            .connect()
            .map_err(|e| format!("Failed to connect to Discord: {}", e))?;

        *client_guard = Some(client);
        info!("Connected to Discord RPC");
        Ok(())
    }

    pub fn disconnect(&self) {
        let mut client_guard = self.client.lock().unwrap();
        if let Some(mut client) = client_guard.take() {
            let _ = client.clear_activity();
            let _ = client.close();
            info!("Disconnected from Discord RPC");
        }
    }

    pub fn update_presence(
        &self,
        station_name: &str,
        metadata: Option<&str>,
        enriched_cover: Option<&str>,
        album_name: Option<&str>,
    ) {
        let enabled = *self.enabled.lock().unwrap();
        if !enabled {
            return;
        }

        let mut client_guard = self.client.lock().unwrap();

        if client_guard.is_none() {
            drop(client_guard);
            if let Err(e) = self.connect() {
                warn!("Failed to reconnect to Discord: {}", e);
                return;
            }
            client_guard = self.client.lock().unwrap();
        }

        if let Some(client) = client_guard.as_mut() {
            let start_timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs() as i64;

            let details = if let Some(meta) = metadata {
                meta.to_string()
            } else {
                "Listening to radio".to_string()
            };

            let state_text = station_name.to_string();
            let version = self.version;
            let small_text = format!("Radiocove v{}", version);

            // Raw JSON, because the activity needs buttons.
            let mut activity_json = serde_json::json!({
                "details": details,
                "state": state_text,
                "type": 2, // Listening
                "timestamps": {
                    "start": start_timestamp
                },
                "buttons": [
                    {
                        "label": "View on GitHub",
                        "url": "https://github.com/xacnio/radiocove"
                    }
                ]
            });

            if let Some(cover_url) = enriched_cover {
                info!("Discord RPC: Using enriched cover: {}", cover_url);
                let large_text = album_name.unwrap_or("Album Cover");
                activity_json["assets"] = serde_json::json!({
                    "large_image": cover_url,
                    "large_text": large_text,
                    "small_image": "https://raw.githubusercontent.com/xacnio/radiocove/refs/heads/master/assets/app/icon.png",
                    "small_text": small_text
                });
            } else {
                info!("Discord RPC: No enriched cover, using default logo");
                activity_json["assets"] = serde_json::json!({
                    "large_image": "radiocove_logo",
                    "large_text": "Radiocove"
                });
            }

            let payload = serde_json::json!({
                "cmd": "SET_ACTIVITY",
                "args": {
                    "pid": std::process::id(),
                    "activity": activity_json
                },
                "nonce": format!("{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos())
            });

            if let Err(e) = client.send(payload, 1) {
                error!("Failed to update Discord presence: {}", e);
                *client_guard = None;
            }
        }
    }

    pub fn clear_presence(&self) {
        let enabled = *self.enabled.lock().unwrap();
        if !enabled {
            return;
        }

        info!("Discord RPC: Clearing presence");

        let mut client_guard = self.client.lock().unwrap();
        if let Some(client) = client_guard.as_mut() {
            match client.clear_activity() {
                Ok(_) => {
                    info!("Discord presence cleared successfully");
                }
                Err(e) => {
                    error!("Failed to clear Discord presence: {}", e);
                    // Reconnecting guarantees a clean state.
                    *client_guard = None;
                }
            }
        }
    }

    pub fn set_enabled(&self, enabled: bool) {
        let mut enabled_guard = self.enabled.lock().unwrap();
        let was_enabled = *enabled_guard;
        *enabled_guard = enabled;
        drop(enabled_guard);

        if enabled {
            let _ = self.connect();
        } else {
            if was_enabled {
                let mut client_guard = self.client.lock().unwrap();
                if let Some(client) = client_guard.as_mut() {
                    let _ = client.clear_activity();
                }
            }
            self.disconnect();
        }
    }

    pub fn is_enabled(&self) -> bool {
        *self.enabled.lock().unwrap()
    }
}

impl Drop for DiscordRpc {
    fn drop(&mut self) {
        self.disconnect();
    }
}
