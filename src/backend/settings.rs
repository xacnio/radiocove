use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::backend::{error::AppError, storage::JsonFile};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub volume: f32,
    pub last_url: Option<String>,
    #[serde(default)]
    pub sort_by: Option<String>,
    #[serde(default)]
    pub sort_order: Option<String>,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
    #[serde(default)]
    pub minimize_to_tray: bool,
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    #[serde(default)]
    pub output_device: Option<String>,
    #[serde(default = "default_skip_ads")]
    pub skip_ads: bool,
    #[serde(default)]
    pub discord_rpc: bool,
    #[serde(default)]
    pub auto_identify: bool,
    #[serde(default = "default_auto_identify_cooldown_success")]
    pub auto_identify_cooldown_success: u32,
    #[serde(default = "default_auto_identify_cooldown_fail")]
    pub auto_identify_cooldown_fail: u32,
    /// Destroy idle hidden WebView windows to free their memory.
    #[serde(default = "default_true")]
    pub main_idle_destroy_enabled: bool,
    #[serde(default = "default_main_idle_grace_secs")]
    pub main_idle_grace_secs: u32,
    #[serde(default = "default_true")]
    pub tray_idle_destroy_enabled: bool,
    #[serde(default = "default_tray_idle_grace_secs")]
    pub tray_idle_grace_secs: u32,
    #[serde(default = "default_true")]
    pub auto_update: bool,
    #[serde(default)]
    pub ui_zoom: Option<f32>,
    #[serde(default)]
    pub last_seen_version: Option<String>,
    #[serde(default)]
    pub player_horizontal: bool,
    #[serde(default)]
    pub station_grid: bool,
    #[serde(default)]
    pub hide_location: bool,
    #[serde(default)]
    pub hide_language: bool,
    #[serde(default)]
    pub hide_tags: bool,
    #[serde(default)]
    pub accent_color: Option<String>,
    #[serde(default)]
    pub mix_accent: bool,
    #[serde(default)]
    pub library_panel_width: Option<f32>,
    #[serde(default)]
    pub player_panel_width: Option<f32>,
    #[serde(default)]
    pub browser_panel_width: Option<f32>,
    #[serde(default)]
    pub sponsor_dismissed: bool,
}

fn default_skip_ads() -> bool {
    true
}
fn default_auto_identify_cooldown_success() -> u32 {
    60
}
fn default_auto_identify_cooldown_fail() -> u32 {
    30
}
fn default_true() -> bool {
    true
}
fn default_main_idle_grace_secs() -> u32 {
    300
}
fn default_tray_idle_grace_secs() -> u32 {
    30
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 0.8,
            last_url: None,
            sort_by: Some("manual".to_string()),
            sort_order: Some("asc".to_string()),
            language: None,
            theme: None,
            minimize_to_tray: true,
            close_to_tray: true,
            output_device: None,
            skip_ads: true,
            discord_rpc: false,
            auto_identify: false,
            auto_identify_cooldown_success: 60,
            auto_identify_cooldown_fail: 30,
            main_idle_destroy_enabled: true,
            main_idle_grace_secs: 300,
            tray_idle_destroy_enabled: true,
            tray_idle_grace_secs: 30,
            auto_update: true,
            ui_zoom: None,
            last_seen_version: None,
            player_horizontal: false,
            station_grid: false,
            hide_location: false,
            hide_language: false,
            hide_tags: false,
            accent_color: None,
            mix_accent: false,
            library_panel_width: None,
            player_panel_width: None,
            browser_panel_width: None,
            sponsor_dismissed: false,
        }
    }
}

impl Settings {
    pub fn load(data_dir: &Path) -> Self {
        Self::file(data_dir).read().unwrap_or_default()
    }

    pub fn update(data_dir: &Path, update: impl FnOnce(&mut Self)) -> Result<Self, AppError> {
        Self::file(data_dir).update(update)
    }

    pub fn reset(data_dir: &Path) -> Result<Self, AppError> {
        let defaults = Self::default();
        Self::file(data_dir).replace(&defaults)?;
        Ok(defaults)
    }

    fn file(data_dir: &Path) -> JsonFile<Self> {
        JsonFile::open(data_dir.join("settings.json"))
    }
}
