use std::path::PathBuf;

use gpui::{rgb, App, Rgba, WindowAppearance};
use gpui_component::{Theme, ThemeMode};
use crate::backend::library::{Library, FILE_NAME};
use serde_json::Value;

/// Shared with the installer and the data folders of earlier releases.
pub const APP_ID: &str = "dev.xacnio.radiocove";

const CSS: &str = include_str!("../assets/theme.css");

pub struct Palette {
    pub primary: Rgba,
    pub secondary: Rgba,
    pub surface: Rgba,
    pub hover: Rgba,
    pub active: Rgba,
    pub border: Rgba,
    pub text: Rgba,
    pub muted: Rgba,
    pub subtle: Rgba,
    pub accent: Rgba,
    pub danger: Rgba,
}

impl Palette {
    pub fn apply(
        preference: Option<&str>,
        accent: Option<&str>,
        mix_accent: bool,
        appearance: WindowAppearance,
        cx: &mut App,
    ) -> Self {
        let light = match preference {
            Some("light") => true,
            Some("dark") => false,
            _ => matches!(
                appearance,
                WindowAppearance::Light | WindowAppearance::VibrantLight
            ),
        };
        let selector = if light { ".light {" } else { ":root {" };
        let root = CSS.split_once(selector).expect("theme variables").1;
        let root = root.split_once('}').expect("end of theme variables").0;
        let preset = accent
            .filter(|preset| *preset != "green")
            .and_then(|preset| {
                let selector = format!(
                    "{}[data-accent=\"{preset}\"] {{",
                    if light { ".light" } else { ":root" }
                );
                CSS.split_once(&selector)
                    .and_then(|(_, block)| block.split_once('}'))
                    .map(|(block, _)| block)
            });
        let color = |name: &str| {
            let property = format!("--{name}: ");
            let read = |block: &str| {
                block
                    .lines()
                    .find_map(|line| line.trim().strip_prefix(&property).map(str::to_owned))
            };
            let value = preset
                .and_then(read)
                .or_else(|| read(root))
                .unwrap_or_else(|| panic!("missing theme color {name}"));
            let channels: Vec<u32> = value
                .trim_end_matches(';')
                .split_whitespace()
                .map(|channel| channel.parse().expect("RGB channel"))
                .collect();
            rgb(channels[0] << 16 | channels[1] << 8 | channels[2])
        };
        let accent = color("accent");
        let tinted = |base: Rgba, factor: f32| {
            if !mix_accent {
                return base;
            }
            Rgba {
                r: base.r + (accent.r - base.r) * factor,
                g: base.g + (accent.g - base.g) * factor,
                b: base.b + (accent.b - base.b) * factor,
                ..base
            }
        };
        let factor = if light { 0.05 } else { 0.08 };
        let palette = Self {
            primary: tinted(color("bg-primary"), factor),
            secondary: tinted(color("bg-secondary"), factor),
            surface: tinted(color("bg-surface"), factor),
            hover: tinted(color("bg-surface-hover"), 0.14),
            active: color("bg-surface-active"),
            border: color("border"),
            text: color("text-primary"),
            muted: color("text-secondary"),
            subtle: color("text-muted"),
            accent,
            danger: color("danger"),
        };
        Theme::change(
            if light {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            },
            None,
            cx,
        );
        let theme = Theme::global_mut(cx);
        theme.font_family = "Manrope".into();
        theme.font_size = gpui::px(16. * crate::ui::scale());
        theme.colors.background = palette.primary.into();
        theme.colors.foreground = palette.text.into();
        theme.colors.input = palette.border.into();
        theme.colors.border = palette.border.into();
        theme.colors.caret = palette.accent.into();
        theme.colors.ring = palette.accent.into();
        theme.colors.muted_foreground = palette.subtle.into();
        theme.colors.popover = palette.secondary.into();
        theme.colors.popover_foreground = palette.text.into();
        theme.colors.slider_bar = palette.text.into();
        theme.colors.slider_thumb = palette.text.into();
        palette
    }
}

pub fn translations(language: Option<&str>) -> Value {
    let system = sys_locale::get_locale().unwrap_or_default();
    let language = language.unwrap_or(&system);
    let data = match language.split(['_', '-', '.']).next() {
        Some("tr") => include_str!("../assets/locales/tr.json"),
        Some("de") => include_str!("../assets/locales/de.json"),
        _ => include_str!("../assets/locales/en.json"),
    };
    serde_json::from_str(data).expect("valid shared translations")
}

pub fn data_directory() -> Option<PathBuf> {
    dirs::data_dir().map(|directory| directory.join(APP_ID))
}

pub fn cache_directory() -> Option<PathBuf> {
    dirs::cache_dir().map(|directory| directory.join(APP_ID))
}

pub fn library() -> Library {
    let path = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .or_else(|| data_directory().map(|directory| directory.join(FILE_NAME)))
        .unwrap_or_else(|| PathBuf::from(FILE_NAME));
    Library::open(path)
}
