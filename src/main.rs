#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod artwork;
mod backend;
mod about;
mod backups;
mod badges;
mod sliders;
mod browser;
mod database;
mod desktop;
mod editor;
mod filters;
mod history;
mod image_search;
mod instance;
mod markdown;
mod marquee;
mod playback;
mod quick_image;
mod player_motion;
mod player_ui;
mod settings;
mod shared;
mod thumbs;
#[cfg(target_os = "linux")]
mod x11;
mod toast;
mod ui;
mod update;
mod visuals;

use std::{path::PathBuf, sync::Arc};

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use gpui_component::{
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
    scroll::{Scrollbar, ScrollbarShow},
    slider::{SliderEvent, SliderState, SliderValue},
    Root,
};
use crate::backend::{
    events::PlaybackEvent,
    library::{self, Library},
    player::types::PlaybackStatus,
    settings::Settings,
    stations::Station,
};
use serde_json::Value;
use tokio::{runtime::Handle, sync::mpsc};

use filters::Group;
use playback::Command;
use shared::Palette;
use visuals::{alpha, blend, icon};

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Library,
    Favorites,
    Settings,
    History,
}

struct StationDrag {
    id: String,
    name: String,
    color: Rgba,
}

impl Render for StationDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .bg(self.color)
            .text_color(rgb(0xffffff))
            .px_3()
            .py_2()
            .rounded_lg()
            .child(self.name.clone())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum PanelEdge {
    Library,
    Player,
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    Browser,
}

struct Resize {
    edge: PanelEdge,
    start: Pixels,
    width: f32,
}

struct Radio {
    palette: Palette,
    logo: Arc<Image>,
    translations: Value,
    settings: Settings,
    desktop: desktop::Desktop,
    mini: Option<WindowHandle<desktop::Mini>>,
    settings_error: Option<String>,
    settings_page: settings::Page,
    confirming_reset: bool,
    audio_devices: Vec<String>,
    default_device: Option<String>,
    history: history::History,
    backup: backups::Backup,
    browser: Option<Entity<browser::Panel>>,
    view: View,
    expanded: Option<Group>,
    filter: Option<(Group, String, String)>,
    library: Vec<Station>,
    store: Library,
    editor: Option<editor::Editor>,
    database: Option<database::Database>,
    database_confirm: bool,
    library_error: Option<String>,
    search: Entity<InputState>,
    _search_subscription: Subscription,
    station_scroll: UniformListScrollHandle,
    selected: Option<Station>,
    status: PlaybackStatus,
    track: Option<String>,
    enriched: Option<Value>,
    station_url: Option<String>,
    stream_bitrate: Option<String>,
    motion: player_motion::PlayerMotion,
    artwork_client: Arc<artwork::ArtworkClient>,
    show_equalizer: bool,
    toasts: toast::Toasts,
    about: about::About,
    quick_image: Option<quick_image::QuickImage>,
    add_choice: bool,
    add_hover: bool,
    choice_hover: Option<&'static str>,
    text_scale: f32,
    tag_popup: Option<badges::Popup>,
    sliders: sliders::Sliders,
    open_select: Option<&'static str>,
    select_bounds: std::rc::Rc<std::cell::RefCell<std::collections::HashMap<&'static str, Bounds<Pixels>>>>,
    window_height: Pixels,
    select_closed: Option<(&'static str, std::time::Instant)>,
    listeners: Option<String>,
    playback_error: Option<String>,
    session: u64,
    volume: f32,
    volume_slider: Entity<SliderState>,
    _volume_subscription: Subscription,
    volume_save: Option<Task<()>>,
    unmuted_volume: f32,
    horizontal: bool,
    library_panel_width: f32,
    player_panel_width: f32,
    browser_panel_width: f32,
    resize: Option<Resize>,
    runtime: Handle,
    commands: mpsc::UnboundedSender<Command>,
}

impl Radio {
    fn label(&self, section: &str, key: &str, fallback: &'static str) -> SharedString {
        self.translations[section][key]
            .as_str()
            .unwrap_or(fallback)
            .to_owned()
            .into()
    }

    fn current_title(&self) -> SharedString {
        if let Some((_, _, title)) = &self.filter {
            return title.clone().into();
        }
        match self.view {
            View::Library => self.label("sidebar", "allRadios", "All Radios"),
            View::Favorites => self.label("sidebar", "favorites", "Favorites"),
            View::History => self.label("sidebar", "identified", "Identified Songs"),
            View::Settings => self.label("settings", "title", "Settings"),
        }
    }

    fn stations(&self, cx: &App) -> Vec<&Station> {
        let stations = &self.library;
        let query = self.search.read(cx).value().trim().to_lowercase();
        let mut visible: Vec<_> = stations
            .iter()
            .filter(|station| {
                (self.view != View::Favorites || station.is_favorite)
                    && self
                        .filter
                        .as_ref()
                        .is_none_or(|(group, filter, _)| group.matches(station, filter))
                    && (query.is_empty() || station.name.to_lowercase().contains(&query))
            })
            .collect();
        match self.settings.sort_by.as_deref() {
            Some("name") => visible.sort_by_cached_key(|station| station.name.to_lowercase()),
            Some("country") => visible.sort_by_cached_key(|station| {
                (station.country.to_lowercase(), station.name.to_lowercase())
            }),
            _ if self.view == View::Favorites => {
                visible.sort_by_key(|station| station.fav_index)
            }
            _ => {}
        }
        if self
            .settings
            .sort_by
            .as_deref()
            .is_some_and(|sort| sort != "manual")
            && self.settings.sort_order.as_deref() == Some("desc")
        {
            visible.reverse();
        }
        visible
    }

    fn select_view(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        self.view = view;
        self.filter = None;
        self.station_scroll.scroll_to_item(0, ScrollStrategy::Top);
        let hint = if view == View::History {
            self.label(
                "identified_songs",
                "searchPlaceholder",
                "Search song or artist...",
            )
        } else {
            self.label("sidebar", "searchRadio", "Search radio...")
        };
        self.search.update(cx, |input, cx| {
            input.set_value("", window, cx);
            input.set_placeholder(hint, window, cx);
        });
        if view == View::Settings {
            // Enumerating devices can take a while; keep the click responsive.
            let request = self.runtime.spawn_blocking(crate::backend::player::audio_devices);
            cx.spawn(async move |this, cx| {
                if let Ok(devices) = request.await {
                    let _ = this.update(cx, |radio, cx| {
                        radio.audio_devices = devices;
                        cx.notify();
                    });
                }
            })
            .detach();
        } else if view == View::History {
            history::refresh(self);
        } else {
            match self.store.read() {
                Ok(stations) => self.set_library(stations),
                Err(error) => self.library_error = Some(error.to_string()),
            }
        }
        cx.notify();
    }

    fn set_library(&mut self, mut stations: Vec<Station>) {
        stations.sort_by_key(|station| station.all_index);
        if let Some(selected) = &mut self.selected {
            if let Some(station) = stations
                .iter()
                .find(|s| s.stationuuid == selected.stationuuid)
            {
                *selected = station.clone();
            }
        }
        self.library = stations;
        self.library_error = None;
    }

    fn save_editor(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = &self.editor else { return };
        let result = if editor.deleting {
            let id = &editor.station.stationuuid;
            self.store
                .update(|stations| stations.retain(|s| &s.stationuuid != id))
        } else {
            let invalid = self.label(
                "editStation",
                "invalidFields",
                "Enter a radio name and a valid HTTP or HTTPS stream URL.",
            );
            let draft = match editor.draft(invalid, cx) {
                Ok(draft) => draft,
                Err(error) => {
                    self.editor.as_mut().unwrap().error = Some(error.to_string());
                    cx.notify();
                    return;
                }
            };
            let mut removed = false;
            let result = self.store.update(|stations| {
                if let Some(current) = stations
                    .iter_mut()
                    .find(|s| s.stationuuid == draft.stationuuid)
                {
                    current.name = draft.name;
                    current.url_resolved = draft.url_resolved;
                    current.favicon = draft.favicon;
                    current.country = draft.country;
                    current.state = draft.state;
                    current.language = draft.language;
                    current.tags = draft.tags;
                    current.is_favorite = draft.is_favorite;
                } else if editor.existing {
                    removed = true;
                } else {
                    library::push(stations, draft);
                }
            });
            if removed {
                if let Ok(stations) = result {
                    self.set_library(stations);
                }
                self.editor.as_mut().unwrap().error = Some(
                    self.label("stationList", "notFound", "No radios found")
                        .to_string(),
                );
                cx.notify();
                return;
            }
            result
        };
        match result {
            Ok(stations) => {
                self.set_library(stations);
                self.editor = None;
            }
            Err(error) => self.editor.as_mut().unwrap().error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn favorite(&mut self, station: Station, cx: &mut Context<Self>) {
        let result = self.store.update(|stations| {
            if let Some(current) = stations
                .iter_mut()
                .find(|s| s.stationuuid == station.stationuuid)
            {
                current.is_favorite = !current.is_favorite;
            }
        });
        match result {
            Ok(stations) => self.set_library(stations),
            Err(error) => self.library_error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn action(&self, id: &'static str, text: SharedString, color: Rgba) -> Stateful<Div> {
        div()
            .id(id)
            .cursor_pointer()
            .rounded_lg()
            .px_3()
            .py_1p5()
            .bg(Rgba { a: 0.12, ..color })
            .text_color(color)
            .text_xs()
            .hover(|style| style.bg(Rgba { a: 0.22, ..color }))
            .child(text)
    }

    fn play(&mut self, station: Station, cx: &mut Context<Self>) {
        self.session += 1;
        if self.settings.last_url.as_deref() != Some(&station.url_resolved) {
            let url = station.url_resolved.clone();
            self.save_settings(|settings| settings.last_url = Some(url));
        }
        self.selected = Some(station.clone());
        self.status = PlaybackStatus::Connecting;
        self.track = None;
        self.enriched = None;
        self.station_url = None;
        self.stream_bitrate = None;
        self.listeners = None;
        self.playback_error = None;
        history::reset_song(self);
        self.request_player_image(true, cx);
        let _ = self.commands.send(Command::Play {
            session: self.session,
            url: station.url_resolved,
            volume: self.volume,
            device: self.settings.output_device.clone(),
            skip_ads: self.settings.skip_ads,
        });
        cx.notify();
    }

    fn toggle(&mut self, cx: &mut Context<Self>) {
        match (self.status, self.selected.clone()) {
            (PlaybackStatus::Stopped, Some(station)) => self.play(station, cx),
            (PlaybackStatus::Paused | PlaybackStatus::Playing, _) => {
                let _ = self.commands.send(Command::Toggle {
                    session: self.session,
                });
            }
            _ => {}
        }
    }

    fn step(&mut self, offset: isize, cx: &mut Context<Self>) {
        let stations = self.stations(cx);
        let active = self.selected.as_ref().and_then(|selected| {
            stations
                .iter()
                .position(|station| station.stationuuid == selected.stationuuid)
        });
        let next = active
            .and_then(|index| index.checked_add_signed(offset))
            .or_else(|| active.is_none().then_some(0));
        if let Some(station) = next
            .and_then(|index| stations.get(index))
            .map(|station| (*station).clone())
        {
            self.play(station, cx);
        }
    }

    fn media_step(&mut self, offset: isize, cx: &mut Context<Self>) {
        let count = self.library.len();
        if count == 0 {
            return;
        }
        let index = self
            .selected
            .as_ref()
            .and_then(|selected| {
                self.library
                    .iter()
                    .position(|station| station.stationuuid == selected.stationuuid)
            })
            .map_or(0, |index| {
                (index as isize + offset).rem_euclid(count as isize) as usize
            });
        self.play(self.library[index].clone(), cx);
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.session += 1;
        self.status = PlaybackStatus::Stopped;
        self.track = None;
        self.enriched = None;
        self.station_url = None;
        self.stream_bitrate = None;
        self.listeners = None;
        self.playback_error = None;
        let _ = self.commands.send(Command::Stop);
        self.sync_desktop();
        cx.notify();
    }

    fn save_settings(&mut self, update: impl FnOnce(&mut Settings)) {
        let dir = shared::data_directory().unwrap_or_else(|| PathBuf::from("."));
        match Settings::update(&dir, update) {
            Ok(settings) => {
                self.settings = settings;
                self.settings_error = None;
            }
            Err(error) => self.settings_error = Some(error.to_string()),
        }
    }

    fn restart_playback(&mut self, cx: &mut Context<Self>) {
        if matches!(
            self.status,
            PlaybackStatus::Playing | PlaybackStatus::Connecting | PlaybackStatus::Reconnecting
        ) {
            if let Some(station) = self.selected.clone() {
                self.play(station, cx);
            }
        }
    }

    fn set_volume(&mut self, value: f32, cx: &mut Context<Self>) {
        self.volume = value.clamp(0.0, 1.0);
        let _ = self.commands.send(Command::Volume(self.volume));
        if self.volume > 0.0 {
            self.unmuted_volume = self.volume;
        }
        let level = self.volume;
        self.volume_save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(250))
                .await;
            let _ = this.update(cx, |radio, cx| {
                radio.save_settings(|settings| settings.volume = level);
                cx.notify();
            });
        }));
        cx.notify();
    }

    fn toggle_mute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let volume = if self.volume == 0.0 {
            self.unmuted_volume
        } else {
            0.0
        };
        self.volume_slider
            .update(cx, |slider, cx| slider.set_value(volume, window, cx));
        self.set_volume(volume, cx);
    }

    fn icon(&self, size: f32) -> Img {
        img(self.logo.clone()).size(px(size))
    }

    fn artwork(&self, station: Option<&Station>, size: f32, circular: bool) -> Div {
        let source = station.map_or(thumbs::Thumb::Missing, |station| {
            thumbs::get(&station.favicon, size * ui::scale())
        });
        let source = match source {
            thumbs::Thumb::Ready(source) => Some(source),
            _ => None,
        };
        div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .overflow_hidden()
            .size(px(size))
            .when(circular, |style| style.rounded_full())
            .when(!circular, |style| style.rounded_lg())
            .bg(self.palette.active)
            .border_1()
            .border_color(alpha(self.palette.border, 0.65))
            .child(if let Some(source) = source {
                let logo = self.logo.clone();
                img(source)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .when(circular, |image| image.rounded_full())
                    .when(!circular, |image| image.rounded_lg())
                    .with_fallback(move || {
                        // The fallback takes the whole slot, so it stays centred.
                        div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(img(logo.clone()).grayscale(true).size(px(size / 2.)).opacity(0.5))
                            .into_any_element()
                    })
                    .into_any_element()
            } else {
                self.icon(size / 2.)
                    .grayscale(true)
                    .opacity(0.42)
                    .into_any_element()
            })
    }

    fn request_player_image(&mut self, station_changed: bool, cx: &mut Context<Self>) {
        let Some(station) = self.selected.as_ref() else {
            return;
        };
        let cover = self
            .enriched
            .as_ref()
            .and_then(|item| item["cover"].as_str())
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
            .or_else(|| self.history.shazam.as_ref().and_then(history::cover_url));
        let is_cover = cover.is_some();
        let logo = Some(station.favicon.clone()).filter(|logo| is_cover && !logo.is_empty());
        let source = cover.unwrap_or_else(|| station.favicon.clone());
        let Some(cancel) = self.motion.request(&source, is_cover, station_changed) else {
            return;
        };
        if source.is_empty() {
            self.motion.show(None, &cancel);
            self.motion.release(None, cx);
            cx.notify();
            return;
        }
        let client = self.artwork_client.clone();
        let motion = !self.motion.reduced;
        let flag = cancel.clone();
        let request = self.runtime.spawn(async move {
            client
                .player_image(&source, logo.as_deref(), is_cover, motion, flag)
                .await
        });
        cx.spawn(async move |this, cx| {
            let image = request.await.ok().flatten();
            let _ = this.update(cx, |radio, cx| {
                radio.motion.show(image, &cancel);
                radio.motion.release(None, cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn update_metadata(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        let song_over = history::stream_title(self, title.as_deref());
        if self.track == title {
            return;
        }
        self.track = title.clone();
        if self.enriched.take().is_some() || song_over {
            self.request_player_image(false, cx);
        }
        let Some(title) = title else { return };
        let Some(station) = self.selected.as_ref().map(|station| station.name.clone()) else {
            return;
        };
        let session = self.session;
        let request = self
            .runtime
            .spawn(async move { crate::backend::metadata::enrich(&title, &station).await });
        cx.spawn(async move |this, cx| {
            let Ok(Some(metadata)) = request.await else {
                return;
            };
            let _ = this.update(cx, |radio, cx| {
                if radio.session != session
                    || metadata["original_title"].as_str() != radio.track.as_deref()
                {
                    return;
                }
                radio.enriched = Some(metadata.clone());
                if metadata["cover"].as_str().is_some_and(|cover| !cover.is_empty()) {
                    radio.request_player_image(false, cx);
                }
                if let Some(directory) = shared::data_directory() {
                    let _ = crate::backend::recognition::save_song(&directory, metadata);
                    if radio.view == View::History {
                        history::refresh(radio);
                    }
                }
                radio.sync_desktop();
                cx.notify();
            });
        })
        .detach();
    }

    fn sync_desktop(&mut self) {
        self.desktop.sync(
            self.status,
            self.selected.as_ref().map(|station| station.name.as_str()),
            self.track.as_deref(),
        );
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        self.desktop.menu(
            |key, fallback| self.label("tray", key, fallback).to_string(),
            self.status,
            self.selected.as_ref().map(|station| station.name.as_str()),
            self.track.as_deref(),
        );
        self.desktop.presence(
            self.settings.discord_rpc,
            self.status,
            self.selected.as_ref(),
            self.track.as_deref(),
            self.enriched.as_ref(),
        );
    }

    fn open_browser(&mut self, url: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        if window.viewport_size().width < px(1000.) {
            browser::open(url, cx.entity().downgrade(), cx);
        } else {
            self.browser = browser::dock(url, cx.entity().downgrade(), window, cx);
            cx.notify();
        }
    }

    fn browser_panel(&self, cx: &Context<Self>) -> Option<Div> {
        #[cfg(any(windows, target_os = "macos"))]
        {
            let panel = self.browser.clone()?;
            let link = panel.read(cx).current_url();
            let p = &self.palette;
            Some(
                div()
                    .w(px(self.browser_panel_width))
                    .relative()
                    .h_full()
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .bg(p.secondary)
                    .border_l_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .h(px(38.))
                            .px_3()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.accent)
                                    .child(self.label("app", "browser", "Browser")),
                            )
                            .child(
                                div()
                                    .flex()
                                    .gap_1()
                                    .child(
                                        self.icon_button("popout-browser", "external-link", 14., p.muted).on_click(
                                            cx.listener(move |this, _, _, cx| {
                                                this.browser = None;
                                                browser::open(
                                                    link.as_deref(),
                                                    cx.entity().downgrade(),
                                                    cx,
                                                );
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .child(
                                        self.icon_button("close-browser", "x", 14., p.muted).on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.browser = None;
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            ),
                    )
                    .child(div().flex_1().min_h_0().pl(px(6.)).child(panel))
                    .child(self.resize_handle(PanelEdge::Browser, cx).absolute().left_0().top_0()),
            )
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = cx;
            None
        }
    }

    fn titlebar(&self, maximized: bool, cx: &Context<Self>) -> Div {
        let p = &self.palette;
        div()
            .flex()
            .items_center()
            .h(px(38.))
            .flex_shrink_0()
            .bg(p.secondary)
            .border_b_1()
            .border_color(p.border)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl_5()
                    .window_control_area(WindowControlArea::Drag)
                    // macOS keeps its own traffic lights on the left, so the title sits in the middle.
                    .when(cfg!(target_os = "macos"), |area| {
                        area.justify_center().pl_0().on_mouse_down(MouseButton::Left, |event, window, _| {
                            if event.click_count == 2 {
                                window.titlebar_double_click();
                            }
                        })
                    })
                    // Linux has no drag area: the window manager is asked to move.
                    .when(cfg!(target_os = "linux"), |area| {
                        area.on_mouse_down(MouseButton::Left, |event, window, _| {
                            if event.click_count == 2 {
                                window.zoom_window();
                            } else {
                                window.start_window_move();
                            }
                        })
                    })
                    .child(self.icon(14.))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.subtle)
                            .child("RADIOCOVE"),
                    ),
            )
            .children(cfg!(any(windows, target_os = "linux")).then(|| {
                div()
                    .flex()
                    .child(
                        self.window_button("minimize", "minus")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if !this.settings.minimize_to_tray || !this.desktop.hide(cx) {
                                    window.minimize_window();
                                }
                            })),
                    )
                    .child(
                        self.window_button("maximize", if maximized { "restore" } else { "square" })
                            .on_click(cx.listener(|this, _, window, _| {
                                this.desktop.toggle_maximize(window)
                            })),
                    )
                    .child(self.window_button("close", "x").on_click(cx.listener(
                        |this, _, window, cx| {
                            // Same rule as closing through the system.
                            if !this.settings.close_to_tray || !this.desktop.hide(cx) {
                                window.remove_window();
                                cx.quit();
                            }
                        },
                    )))
            }))
    }

    /// Edge grips for the undecorated Linux window.
    fn window_edges(&self) -> Vec<Div> {
        let edge = |edge: ResizeEdge| {
            let grip = div().absolute().on_mouse_down(MouseButton::Left, move |_, window, cx| {
                cx.stop_propagation();
                window.start_window_resize(edge);
            });
            let (side, corner) = (px(5.), px(12.));
            match edge {
                ResizeEdge::Top => grip.top_0().left(corner).right(corner).h(side).cursor_ns_resize(),
                ResizeEdge::Bottom => grip.bottom_0().left(corner).right(corner).h(side).cursor_ns_resize(),
                ResizeEdge::Left => grip.left_0().top(corner).bottom(corner).w(side).cursor_ew_resize(),
                ResizeEdge::Right => grip.right_0().top(corner).bottom(corner).w(side).cursor_ew_resize(),
                ResizeEdge::TopLeft => grip.top_0().left_0().size(corner).cursor_nwse_resize(),
                ResizeEdge::BottomRight => grip.bottom_0().right_0().size(corner).cursor_nwse_resize(),
                ResizeEdge::TopRight => grip.top_0().right_0().size(side).cursor_nesw_resize(),
                ResizeEdge::BottomLeft => grip.bottom_0().left_0().size(corner).cursor_nesw_resize(),
            }
        };
        [
            ResizeEdge::Top,
            ResizeEdge::Bottom,
            ResizeEdge::Left,
            ResizeEdge::Right,
            ResizeEdge::TopLeft,
            ResizeEdge::TopRight,
            ResizeEdge::BottomLeft,
            ResizeEdge::BottomRight,
        ]
        .map(edge)
        .into()
    }

    fn window_button(&self, id: &'static str, symbol: &'static str) -> Stateful<Div> {
        div()
            .id(id)
            .group(id)
            .flex()
            .justify_center()
            .items_center()
            .w(px(40.))
            .h(px(37.))
            .text_color(self.palette.muted)
            .hover(|style| {
                style.bg(if id == "close" {
                    self.palette.danger
                } else {
                    self.palette.hover
                })
            })
            .child(
                icon(symbol, 14., self.palette.subtle)
                    // White on the red close button; grey is unreadable there.
                    .when(id == "close", |icon| {
                        icon.group_hover(id, |style| style.text_color(gpui::white()))
                    }),
            )
    }

    fn resize_handle(&self, edge: PanelEdge, cx: &Context<Self>) -> Stateful<Div> {
        let p = &self.palette;
        div()
            .id(match edge {
                PanelEdge::Library => "resize-library",
                PanelEdge::Player => "resize-player",
                PanelEdge::Browser => "resize-browser",
            })
            .w(px(4.))
            .h_full()
            .flex_shrink_0()
            .cursor_col_resize()
            .hover(|style| style.bg(p.accent))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, _| {
                    let width = match edge {
                        PanelEdge::Library => this.library_panel_width,
                        PanelEdge::Player => this.player_panel_width,
                        PanelEdge::Browser => this.browser_panel_width,
                    };
                    this.resize = Some(Resize {
                        edge,
                        start: event.position.x,
                        width,
                    });
                }),
            )
    }

    /// Ctrl +/-/0 and Ctrl+wheel zoom.
    fn zoom(&mut self, direction: Option<i32>, cx: &mut Context<Self>) {
        let current = self.settings.ui_zoom.unwrap_or(1.);
        let next = direction.map_or(1., |direction| ui::step(current, direction));
        if (next - current).abs() < f32::EPSILON {
            return;
        }
        self.save_settings(|settings| settings.ui_zoom = (next != 1.).then_some(next));
        ui::set(self.text_scale * next);
        gpui_component::Theme::global_mut(cx).font_size = gpui::px(16. * ui::scale());
        cx.refresh_windows();
        cx.notify();
    }

    fn resize_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some(resize) = &self.resize else { return };
        let delta = f32::from(event.position.x - resize.start) / ui::scale();
        match resize.edge {
            PanelEdge::Library => {
                self.library_panel_width = (resize.width + delta).clamp(175., 340.)
            }
            PanelEdge::Player => self.player_panel_width = (resize.width - delta).clamp(220., 380.),
            PanelEdge::Browser => {
                self.browser_panel_width = (resize.width - delta).clamp(300., 900.)
            }
        }
        cx.notify();
    }

    fn resize_end(&mut self, cx: &mut Context<Self>) {
        if let Some(resize) = self.resize.take() {
            let sidebar = self.library_panel_width;
            let player = self.player_panel_width;
            let browser = self.browser_panel_width;
            self.save_settings(|settings| match resize.edge {
                PanelEdge::Library => settings.library_panel_width = Some(sidebar),
                PanelEdge::Player => settings.player_panel_width = Some(player),
                PanelEdge::Browser => settings.browser_panel_width = Some(browser),
            });
            cx.notify();
        }
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let sponsor = (!self.settings.sponsor_dismissed).then(|| self.sponsor_card(cx));
        let p = &self.palette;
        let nav = |view, id, key, fallback, symbol, footer| {
            let active = self.view == view && self.filter.is_none();
            let color = if active { p.accent } else { p.muted };
            div()
                .id(id)
                .flex()
                .items_center()
                .h(px(40.))
                .gap_3()
                .px_3()
                .rounded_lg()
                .text_color(color)
                .cursor_pointer()
                .when(footer, |row| row.font_weight(FontWeight::SEMIBOLD))
                .hover(|row| row.bg(p.hover))
                .when(active, |row| row.bg(alpha(p.accent, 0.15)))
                .child(icon(symbol, 18., color))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .child(self.label("sidebar", key, fallback)),
                )
                .on_click(
                    cx.listener(move |this, _, window, cx| this.select_view(view, window, cx)),
                )
        };
        div()
            .flex()
            .flex_col()
            .w(px(self.library_panel_width))
            .flex_shrink_0()
            .min_h_0()
            .bg(p.secondary)
            .border_r_1()
            .border_color(p.border)
            .child(
                div().p_3().pb_2().child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .h(px(50.))
                        .rounded_lg()
                        .bg(p.surface)
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .size_8()
                                .flex_shrink_0()
                                .bg(alpha(p.accent, 0.13))
                                .border_1()
                                .border_color(alpha(p.accent, 0.19))
                                .child(div().size(px(15.)).rounded(px(4.)).bg(p.accent)),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BLACK)
                                        .text_color(p.accent)
                                        .truncate()
                                        .child(
                                            self.label("sidebar", "myLibrary", "My Library")
                                                .to_uppercase(),
                                        ),
                                )
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .italic()
                                        .text_color(p.subtle)
                                        .truncate()
                                        .child(format!(
                                            "{} {}",
                                            self.library.len(),
                                            self.label("common", "stations", "radios")
                                        )),
                                ),
                        ),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .gap(px(2.))
                    .px_3()
                    .child(nav(
                        View::Library,
                        "library",
                        "allRadios",
                        "All Radios",
                        "radio",
                        false,
                    ).flex_shrink_0())
                    .child(nav(
                        View::Favorites,
                        "favorites",
                        "favorites",
                        "Favorites",
                        "heart",
                        false,
                    ).flex_shrink_0())
                    .child(Group::render(self, cx)),
            )
            .child(
                div()
                    .border_t_1()
                    .border_color(p.border)
                    .px_3()
                    .py(px(9.))
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .children(sponsor)
                    .child(nav(
                        View::History,
                        "identified",
                        "identified",
                        "Identified Songs",
                        "history",
                        true,
                    ))
                    .child(nav(
                        View::Settings,
                        "settings",
                        "settings",
                        "Settings",
                        "settings",
                        true,
                    )),
            )
    }

    fn sponsor_card(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = &self.palette;
        let pink = about::PINK;
        div()
            .id("sponsor-card")
            .mb_2()
            .p_3()
            .rounded_lg()
            .cursor_pointer()
            .bg(alpha(pink, 0.08))
            .border_1()
            .border_color(alpha(pink, 0.2))
            .hover(|card| card.bg(alpha(pink, 0.14)))
            .on_click(|_, _, cx| cx.open_url(about::SPONSOR_URL))
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_2()
                    .child(div().pt(px(1.)).child(icon("heart-filled", 14., pink)))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(self.label("sidebar", "sponsorTitle", "Support Radiocove")),
                    )
                    .child(
                        div()
                            .id("sponsor-dismiss")
                            .flex()
                            .items_center()
                            .justify_center()
                            .size(px(20.))
                            .flex_shrink_0()
                            .rounded_md()
                            .hover(|button| button.bg(p.hover))
                            .child(icon("x", 12., p.subtle))
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.stop_propagation();
                                this.save_settings(|settings| settings.sponsor_dismissed = true);
                                cx.notify();
                            })),
                    ),
            )
            .child(
                div()
                    .mt_1()
                    .text_size(px(11.))
                    .text_color(p.subtle)
                    .child(self.label(
                        "sidebar",
                        "sponsorText",
                        "Enjoying the app? Sponsor its development on GitHub.",
                    )),
            )
    }

    fn library_actions(&self, cx: &Context<Self>) -> impl IntoElement {
        let p = &self.palette;
        let hovered = self.add_hover;
        let color = if hovered { rgb(0xffffff) } else { p.accent };
        div()
            .id("add-radio")
            .flex()
            .items_center()
            .gap(px(8.))
            .px_3()
            .py(px(6.))
            .rounded_lg()
            .cursor_pointer()
            .bg(if hovered { p.accent } else { alpha(p.accent, 0.1) })
            .text_color(color)
            .text_size(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                this.add_hover = *hovered;
                cx.notify();
            }))
            .child(icon("plus", 14., color))
            .child(self.label("stationList", "addRadio", "Add Radio"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.add_choice = true;
                cx.notify();
            }))
    }

    fn add_choice_modal(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        if !self.add_choice {
            return None;
        }
        let p = &self.palette;
        let label = |key, fallback| self.label("app", key, fallback);
        let hovered = self.choice_hover;
        let card = |id: &'static str, symbol: &'static str, title: SharedString, desc: SharedString| {
            let on = hovered == Some(id);
            let color = if on { p.accent } else { p.text };
            div()
                .id(id)
                .w_full()
                .py_4()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .rounded_lg()
                .cursor_pointer()
                .bg(if on { alpha(p.accent, 0.1) } else { p.surface })
                .border_1()
                .border_color(p.border)
                .text_color(color)
                .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                    this.choice_hover = if *hovered { Some(id) } else { None };
                    cx.notify();
                }))
                .child(icon(symbol, 28., color))
                .child(div().font_weight(FontWeight::BOLD).text_color(color).child(title))
                .child(
                    div()
                        .text_size(px(12.))
                        .text_color(if on { alpha(p.accent, 0.8) } else { p.subtle })
                        .child(desc),
                )
        };
        Some(
            div()
                .id("add-choice-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .bg(rgba(0x00000080))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.add_choice = false;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("add-choice-card")
                        .w_full()
                        .max_w(px(384.))
                        .rounded_xl()
                        .overflow_hidden()
                        .bg(p.secondary)
                        .border_1()
                        .border_color(p.border)
                        .shadow_2xl()
                        .flex()
                        .flex_col()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .justify_between()
                                .px_4()
                                .py_3()
                                .bg(p.surface)
                                .border_b_1()
                                .border_color(p.border)
                                .child(
                                    div()
                                        .text_size(px(18.))
                                        .font_weight(FontWeight::BOLD)
                                        .child(label("addRadioTitle", "Add New Radio")),
                                )
                                .child(
                                    self.icon_button("add-choice-close", "x", 16., p.muted)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.add_choice = false;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .p_6()
                                .flex()
                                .flex_col()
                                .gap_4()
                                .child(
                                    div()
                                        .text_center()
                                        .text_size(px(14.))
                                        .text_color(p.subtle)
                                        .child(label("addRadioMsg", "How would you like to add a radio?")),
                                )
                                .child(
                                    card(
                                        "add-manual",
                                        "pencil",
                                        label("addManual", "Add Manually"),
                                        label("addManualDesc", "Add with your own stream link"),
                                    )
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.add_choice = false;
                                        this.editor =
                                            Some(editor::Editor::new(None, false, window, cx));
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    card(
                                        "add-database",
                                        "globe",
                                        label("addFromDB", "Search from Radio Database"),
                                        label("addFromDBDesc", "Find ready radios and save to your list"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(9.))
                                            .text_color(alpha(p.subtle, 0.8))
                                            .child(format!(
                                                "radio-browser.info \u{2022} {}",
                                                label("thirdPartyApi", "3rd Party API")
                                            )),
                                    )
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.add_choice = false;
                                        this.database_confirm = true;
                                        cx.notify();
                                    })),
                                )
                                .when(cfg!(any(windows, target_os = "macos")), |body| {
                                    body.child(
                                        div()
                                            .id("add-browser")
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .gap_2()
                                            .py_2()
                                            .rounded_lg()
                                            .cursor_pointer()
                                            .text_size(px(12.))
                                            .text_color(if hovered == Some("add-browser") { p.text } else { p.subtle })
                                            .bg(if hovered == Some("add-browser") { p.hover } else { rgba(0x00000000) })
                                            .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                                                this.choice_hover = if *hovered { Some("add-browser") } else { None };
                                                cx.notify();
                                            }))
                                            .child(icon(
                                                "globe",
                                                14.,
                                                if hovered == Some("add-browser") { p.text } else { p.subtle },
                                            ))
                                            .child(label("browser", "Browser"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.add_choice = false;
                                                this.open_browser(None, window, cx);
                                            })),
                                    )
                                }),
                        ),
                ),
        )
    }

    fn view_options(&self, cx: &Context<Self>) -> impl IntoElement {
        let p = &self.palette;
        let radio = cx.entity().downgrade();
        let choices = [
            (
                0,
                self.label("stationList", "hideLocation", "Hide Location"),
                self.settings.hide_location,
            ),
            (
                1,
                self.label("stationList", "hideLanguage", "Hide Language"),
                self.settings.hide_language,
            ),
            (
                2,
                self.label("stationList", "hideTags", "Hide Tags"),
                self.settings.hide_tags,
            ),
            (
                3,
                self.label("stationList", "listMode", "List"),
                !self.settings.station_grid,
            ),
            (
                4,
                self.label("stationList", "gridMode", "Grid"),
                self.settings.station_grid,
            ),
        ];
        Button::new("view-options")
            .cursor_pointer()
            .ghost()
            .size(px(28.))
            .tooltip(self.label("stationList", "viewSettingsTitle", "View Settings"))
            .child(icon("sliders-horizontal", 16., p.subtle))
            .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, _| {
                choices.iter().fold(menu, |menu, (index, label, enabled)| {
                    let (index, enabled) = (*index, *enabled);
                    let radio = radio.clone();
                    let menu = if index == 3 {
                        menu.item(PopupMenuItem::separator())
                    } else {
                        menu
                    };
                    menu.item(PopupMenuItem::new(label.clone()).checked(enabled).on_click(
                        move |_, _, cx| {
                            let _ = radio.update(cx, |this, cx| {
                                this.save_settings(|settings| match index {
                                    0 => settings.hide_location = !enabled,
                                    1 => settings.hide_language = !enabled,
                                    2 => settings.hide_tags = !enabled,
                                    3 => settings.station_grid = false,
                                    _ => settings.station_grid = true,
                                });
                                cx.notify();
                            });
                        },
                    ))
                })
            })
    }

    fn station_list(&self, width: Pixels, cx: &mut Context<Self>) -> Div {
        let p = &self.palette;
        let stations: Vec<_> = self.stations(cx).into_iter().cloned().collect();
        let grid = self.settings.station_grid;
        let available = (f32::from(width) - 42.).max(220.);
        let columns = ((available + 16.) / 182.).floor().max(2.) as usize;
        let tile = ((available - (columns - 1) as f32 * 16.) / columns as f32).max(90.);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .px_4()
                    .pt_3()
                    .pb_2()
                    .gap_3()
                    .bg(blend(p.primary, p.secondary, 0.5))
                    .border_b_1()
                    .border_color(p.border)
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .min_w_0()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .text_lg()
                                            .min_w_0()
                                            .font_weight(FontWeight::BOLD)
                                            .child(
                                                self.icon_button(
                                                    "back-library",
                                                    "arrow-left",
                                                    16.,
                                                    p.subtle,
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.select_view(View::Library, window, cx)
                                                })),
                                            )
                                            .child(icon(
                                                if self.view == View::Favorites {
                                                    "heart"
                                                } else {
                                                    "radio"
                                                },
                                                18.,
                                                p.accent,
                                            ))
                                            .child(div().truncate().child(self.current_title())),
                                    )
                                    .child(
                                        div().pl_1().text_size(px(10.)).text_color(p.subtle).child(
                                            format!(
                                                "{} {}",
                                                stations.len(),
                                                self.label("common", "stations", "radios")
                                            ),
                                        ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .flex_shrink_0()
                                    .child(self.library_actions(cx))
                                    .child(self.view_options(cx)),
                            ),
                    )
                    .children(
                        self.library_error.as_ref().map(|message| {
                            div().text_xs().text_color(p.danger).child(message.clone())
                        }),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div().flex_1().min_w_0().child(
                                    Input::new(&self.search)
                                        .prefix(icon("search", 14., p.subtle))
                                        .h(px(34.))
                                        .rounded_lg()
                                        .bg(p.surface)
                                        .text_size(px(12.)),
                                ),
                            )
                            .children(
                                Some(self.station_options(cx)),
                            ),
                    ),
            )
            .when(stations.is_empty(), |body| {
                let error = &self.library_error;
                let message = if let Some(error) = error {
                    error.clone().into()
                } else if self.view == View::Favorites && self.search.read(cx).value().is_empty() {
                    self.label(
                        "stationList",
                        "noFavorites",
                        "You haven't added any favorite radios yet",
                    )
                } else {
                    self.label("stationList", "notFound", "No radios found")
                };
                body.child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_sm()
                        .text_color(p.muted)
                        .p_4()
                        .child(
                            if self.view == View::Library
                                && self.filter.is_none()
                                && self.library.is_empty()
                                && self.library_error.is_none()
                                && self.search.read(cx).value().trim().is_empty()
                            {
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap_3()
                                    .p_4()
                                    .child(self.icon(56.))
                                    .child(
                                        div()
                                            .text_lg()
                                            .text_color(p.text)
                                            .font_weight(FontWeight::BOLD)
                                            .child(self.label(
                                                "setup",
                                                "languageWelcomeTitle",
                                                "Welcome to Radiocove",
                                            )),
                                    )
                                    .child(self.label(
                                        "setup",
                                        "emptyLibraryHint",
                                        "Add a radio or restore a backup to start listening.",
                                    ))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap_2()
                                            .child(
                                                self.action(
                                                    "welcome-add",
                                                    self.label(
                                                        "stationList",
                                                        "addRadio",
                                                        "Add Radio",
                                                    ),
                                                    p.accent,
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.editor = Some(editor::Editor::new(
                                                        None, false, window, cx,
                                                    ));
                                                    cx.notify();
                                                })),
                                            )
                                            .child(
                                                self.action(
                                                    "welcome-import",
                                                    self.label(
                                                        "settings",
                                                        "importBackup",
                                                        "Import (Restore)",
                                                    ),
                                                    p.muted,
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.select_view(View::Settings, window, cx);
                                                    this.settings_page = settings::Page::Backup;
                                                    this.backup_pick(cx);
                                                })),
                                            ),
                                    )
                                    .into_any_element()
                            } else {
                                message.into_any_element()
                            },
                        ),
                )
            })
            .when(!stations.is_empty(), |body| {
                let row_count = if grid {
                    stations.len().div_ceil(columns)
                } else {
                    stations.len()
                };
                body.child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h_0()
                        .mt(px(if grid { 16. } else { 8. }))
                        .child(
                            uniform_list(
                                if grid { "station-grid" } else { "stations" },
                                row_count,
                                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                                    range
                                        .map(|index| {
                                            if grid {
                                                let start = index * columns;
                                                div()
                                                    .id(index)
                                                    .flex()
                                                    .h(px(tile + 16.))
                                                    .px_4()
                                                    .gap_4()
                                                    .py_2()
                                                    .children(
                                                        stations[start
                                                            ..stations.len().min(start + columns)]
                                                            .iter()
                                                            .enumerate()
                                                            .map(|(col, station)| {
                                                                this.grid_station(
                                                                    col,
                                                                    station.clone(),
                                                                    tile,
                                                                    cx,
                                                                )
                                                            }),
                                                    )
                                                    .into_any_element()
                                            } else {
                                                this.station_row(index, stations[index].clone(), f32::from(width), cx)
                                                    .into_any_element()
                                            }
                                        })
                                        .collect()
                                }),
                            )
                            .track_scroll(self.station_scroll.clone())
                            .flex_1()
                            .min_h_0()
                            .w_full(),
                        )
                        .child(
                            Scrollbar::vertical(&self.station_scroll)
                                .scrollbar_show(ScrollbarShow::Always),
                        ),
                )
            })
    }

    fn station_options(&self, cx: &Context<Self>) -> Div {
        let p = &self.palette;
        let sort = self.settings.sort_by.as_deref().unwrap_or("manual");
        let descending = self.settings.sort_order.as_deref() == Some("desc");
        let choices = [
            ("manual", self.label("common", "manual", "Manual")),
            ("name", self.label("common", "name", "Name")),
            ("country", self.label("common", "country", "Country")),
        ];
        let title = choices
            .iter()
            .find(|(key, _)| key == &sort)
            .unwrap_or(&choices[0])
            .1
            .clone();
        let radio = cx.entity().downgrade();
        let active = sort.to_owned();
        div()
            .flex()
            .items_center()
            .h(px(34.))
            .gap_1()
            .px_1()
            .flex_shrink_0()
            .rounded_lg()
            .bg(p.surface)
            .border_1()
            .border_color(p.border)
            .child(
                Button::new("sort-menu")
                    .cursor_pointer()
                    .ghost()
                    .h(px(30.))
                    .px_2()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(div().flex().items_center().gap_2().child(title).child(icon(
                        "chevron-down",
                        11.,
                        p.subtle,
                    )))
                    .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, _| {
                        choices.iter().fold(menu, |menu, (id, label)| {
                            let radio = radio.clone();
                            let id = *id;
                            menu.item(
                                PopupMenuItem::new(label.clone())
                                    .checked(active == id)
                                    .on_click(move |_, _, cx| {
                                        let _ = radio.update(cx, |this, cx| {
                                            this.save_settings(|settings| {
                                                settings.sort_by = Some(id.into())
                                            });
                                            cx.notify();
                                        });
                                    }),
                            )
                        })
                    }),
            )
            .child(
                self.icon_button(
                    "sort-direction",
                    if descending {
                        "arrow-down-narrow-wide"
                    } else {
                        "arrow-up-narrow-wide"
                    },
                    14.,
                    if sort == "manual" {
                        alpha(p.subtle, 0.45)
                    } else {
                        p.accent
                    },
                )
                .when(sort != "manual", |button| {
                    button.on_click(cx.listener(move |this, _, _, cx| {
                        this.save_settings(|settings| {
                            settings.sort_order =
                                Some(if descending { "asc" } else { "desc" }.into())
                        });
                        cx.notify();
                    }))
                }),
            )
    }

    fn icon_button(
        &self,
        id: &'static str,
        name: &'static str,
        size: f32,
        color: Rgba,
    ) -> Stateful<Div> {
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .size(px(28.))
            .rounded_md()
            .cursor_pointer()
            .hover(|style| style.bg(self.palette.hover))
            .child(icon(name, size, color))
    }

    fn grid_station(
        &self,
        index: usize,
        station: Station,
        tile: f32,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = &self.palette;
        let favorite = self
            .library
            .iter()
            .any(|item| item.stationuuid == station.stationuuid && item.is_favorite);
        let active = self
            .selected
            .as_ref()
            .is_some_and(|item| item.stationuuid == station.stationuuid);
        let has_art = artwork::image_source(&station.favicon).is_some();
        let to_play = station.clone();
        let to_edit = station.clone();
        let country = station.country.clone();
        let title = station.name.clone();

        div()
            .id(index)
            .group("station-tile")
            .relative()
            .size(px(tile))
            .flex_shrink_0()
            .rounded(px(16.))
            .overflow_hidden()
            .border_1()
            .border_color(if active { p.accent } else { p.border })
            .bg(p.surface)
            .child(
                div()
                    .id("play-grid")
                    .absolute()
                    .inset_0()
                    .cursor_pointer()
                    .child(self.artwork(Some(&station), tile, false))
                    .on_click(cx.listener(move |this, _, _, cx| this.play(to_play.clone(), cx))),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(relative(0.44))
                    .bg(linear_gradient(
                        180.,
                        linear_color_stop(alpha(p.primary, 0.), 0.),
                        linear_color_stop(alpha(p.primary, 0.94), 1.),
                    ))
                    .when(has_art && !active, |overlay| {
                        overlay
                            .opacity(0.)
                            .group_hover("station-tile", |style| style.opacity(1.))
                    }),
            )
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_3()
                    .px_3()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .when(has_art && !active, |overlay| {
                        overlay
                            .opacity(0.)
                            .group_hover("station-tile", |style| style.opacity(1.))
                    })
                    .child(
                        div()
                            .w_full()
                            .truncate()
                            .text_center()
                            .text_color(p.text)
                            .text_size(px(16.))
                            .font_weight(FontWeight::EXTRA_BOLD)
                            .child(title),
                    )
                    .children(
                        (!self.settings.hide_location && !country.is_empty()).then(|| {
                            div()
                                .max_w_full()
                                .truncate()
                                .px_2()
                                .rounded_full()
                                .bg(alpha(p.text, 0.14))
                                .text_color(p.text)
                                .text_size(px(10.))
                                .child(country.to_uppercase())
                        }),
                    ),
            )
            .children(active.then(|| {
                div()
                    .absolute()
                    .left_3()
                    .top_3()
                    .size(px(10.))
                    .rounded_full()
                    .bg(p.accent)
            }))
            .child(
                div()
                    .absolute()
                    .top_2()
                    .right_2()
                    .when(!active && !favorite, |button| {
                        button
                            .opacity(0.)
                            .group_hover("station-tile", |style| style.opacity(1.))
                    })
                    .child(
                        self.icon_button(
                            "favorite-grid",
                            if favorite { "heart-filled" } else { "heart" },
                            16.,
                            p.text,
                        )
                        .rounded_full()
                        .bg(alpha(p.primary, 0.55))
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.favorite(station.clone(), cx)),
                        ),
                    ),
            )
            .child(
            div()
                .absolute()
                .top_2()
                .left_2()
                .opacity(0.)
                .group_hover("station-tile", |style| style.opacity(1.))
                .child(
                    self.icon_button("edit-grid", "ellipsis", 16., p.text)
                        .rounded_full()
                        .bg(alpha(p.primary, 0.55))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.editor = Some(editor::Editor::new(
                                Some(to_edit.clone()),
                                true,
                                window,
                                cx,
                            ));
                            cx.notify();
                        })),
                )
            )
    }

    fn reorder(&mut self, source: &str, target: &str, cx: &mut Context<Self>) {
        if source == target {
            return;
        }
        let favorites = self.view == View::Favorites;
        let result = self.store.update(|stations| {
            let mut order: Vec<_> = stations
                .iter_mut()
                .filter(|station| !favorites || station.is_favorite)
                .collect();
            order.sort_by_key(|station| {
                if favorites {
                    station.fav_index
                } else {
                    station.all_index
                }
            });
            let Some(from) = order
                .iter()
                .position(|station| station.stationuuid == source)
            else {
                return;
            };
            let Some(to) = order
                .iter()
                .position(|station| station.stationuuid == target)
            else {
                return;
            };
            let station = order.remove(from);
            order.insert(to, station);
            for (position, station) in order.into_iter().enumerate() {
                if favorites {
                    station.fav_index = (position + 1) as i32;
                } else {
                    station.all_index = (position + 1) as i32;
                }
            }
        });
        match result {
            Ok(stations) => self.set_library(stations),
            Err(error) => self.library_error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn station_row(
        &self,
        index: usize,
        station: Station,
        row_width: f32,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let p = &self.palette;
        let active = self
            .selected
            .as_ref()
            .is_some_and(|selected| selected.stationuuid == station.stationuuid);
        let favorite = self
            .library
            .iter()
            .any(|item| item.stationuuid == station.stationuuid && item.is_favorite);
        let draggable = self.filter.is_none()
            && self.search.read(cx).value().is_empty()
            && self.settings.sort_by.as_deref().unwrap_or("manual") == "manual";
        let drag = StationDrag {
            id: station.stationuuid.clone(),
            name: station.name.clone(),
            color: p.hover,
        };
        let target = station.stationuuid.clone();
        let station_to_play = station.clone();
        let station_to_edit = station.clone();
        let items = badges::items(&station, &self.settings);
        let (visible, hidden) = badges::split(items, row_width);
        let radio = cx.entity().downgrade();
        let edit_label = self.label("ctx", "edit", "Edit Custom Radio");
        let play_label = self.label("playing", "play", "Play");
        let quick_label = self.label("ctx", "quickImage", "Quick Image");
        let quick_auto_label = self.label("ctx", "quickImageFirst", "Quick Image (Auto)");
        let delete_label = self.label("ctx", "delete", "Delete Custom Radio");
        let for_menu = station.clone();
        let row = div()
            .id("station-content")
            .size_full()
            .flex()
            .items_center()
            .gap_3()
            .px(px(10.))
            .relative()
            .rounded_lg()
            .border_1()
            .border_color(rgba(0x00000000))
            .cursor_pointer()
            .hover(|style| style.bg(alpha(p.surface, 0.65)))
            .when(active, |style| {
                style
                    .bg(alpha(p.accent, 0.10))
                    .border_color(alpha(p.accent, 0.28))
                    .child(
                        div()
                            .absolute()
                            .left(px(3.))
                            .top(px(14.))
                            .bottom(px(14.))
                            .w(px(3.))
                            .rounded_full()
                            .bg(p.accent),
                    )
            })
            .when(draggable, |row| {
                row.on_drag(drag, |drag, _, _, cx| {
                    cx.new(|_| StationDrag {
                        id: drag.id.clone(),
                        name: drag.name.clone(),
                        color: drag.color,
                    })
                })
                .on_drop(cx.listener(move |this, item: &StationDrag, _, cx| {
                    this.reorder(&item.id, &target, cx);
                }))
            })
            .child(self.artwork(Some(&station), 44., false))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .line_height(px(18.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(station.name.clone()),
                    )
                    .child(badges::render(self, &station, visible, hidden, cx)),
            )
            .child(
                self.icon_button(
                    "favorite",
                    if favorite { "heart-filled" } else { "heart" },
                    17.,
                    if favorite { p.accent } else { p.subtle },
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.favorite(station.clone(), cx);
                })),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.play(station_to_play.clone(), cx)));

        div()
            .id(index)
            .h(px(68.))
            .pl_2()
            .pr(px(18.))
            .py(px(2.))
            .child(row.context_menu(move |menu, _, _| {
                let play_radio = radio.clone();
                let play_station = for_menu.clone();
                let edit_radio = radio.clone();
                let edit_station = station_to_edit.clone();
                let image_radio = radio.clone();
                let image_station = station_to_edit.clone();
                let auto_radio = radio.clone();
                let auto_station = station_to_edit.clone();
                let delete_radio = radio.clone();
                let delete_station = station_to_edit.clone();
                menu.item(
                    PopupMenuItem::new(play_label.clone()).on_click(move |_, _, cx| {
                        let _ =
                            play_radio.update(cx, |this, cx| this.play(play_station.clone(), cx));
                    }),
                )
                .item(
                    PopupMenuItem::new(edit_label.clone()).on_click(move |_, window, cx| {
                        let _ = edit_radio.update(cx, |this, cx| {
                            this.editor = Some(editor::Editor::new(
                                Some(edit_station.clone()),
                                true,
                                window,
                                cx,
                            ));
                            cx.notify();
                        });
                    }),
                )
                .item(
                    PopupMenuItem::new(quick_label.clone()).on_click(move |_, window, cx| {
                        let _ = image_radio.update(cx, |this, cx| {
                            quick_image::start(this, image_station.clone(), false, window, cx)
                        });
                    }),
                )
                .item(
                    PopupMenuItem::new(quick_auto_label.clone()).on_click(move |_, window, cx| {
                        let _ = auto_radio.update(cx, |this, cx| {
                            quick_image::start(this, auto_station.clone(), true, window, cx)
                        });
                    }),
                )
                .item(PopupMenuItem::separator()).item(
                    PopupMenuItem::new(delete_label.clone()).on_click(move |_, window, cx| {
                        let _ = delete_radio.update(cx, |this, cx| {
                            let mut dialog = editor::Editor::new(
                                Some(delete_station.clone()),
                                true,
                                window,
                                cx,
                            );
                            dialog.deleting = true;
                            this.editor = Some(dialog);
                            cx.notify();
                        });
                    }),
                )
            }))
    }

    fn control(&self, id: &'static str, glyph: &'static str, primary: bool) -> Stateful<Div> {
        let p = &self.palette;
        div()
            .id(id)
            .flex()
            .items_center()
            .justify_center()
            .size_8()
            .rounded_full()
            .cursor_pointer()
            .text_color(p.muted)
            .hover(|style| style.bg(if primary { p.muted } else { p.hover }))
            .when(primary, |style| {
                style.size_9().bg(p.text).text_color(p.primary)
            })
            .child(glyph)
    }
}

impl Render for Radio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Windows, macOS, and Linux without server decorations, draw their own title bar.
        let custom_titlebar = cfg!(any(windows, target_os = "macos"))
            || cfg!(target_os = "linux")
                && matches!(window.window_decorations(), Decorations::Client { .. });
        window.set_rem_size(gpui::px(16. * ui::scale()));
        for image in thumbs::take_evicted() {
            let _ = window.drop_image(image);
        }
        self.window_height = window.viewport_size().height;
        self.toasts.advance(window);
        let identifying = self.history.busy;
        self.motion.advance(
            self.status,
            self.volume,
            identifying,
            self.selected.is_some(),
            window,
            cx,
        );
        let browser_width = if self.browser.is_some() {
            self.browser_panel_width
        } else {
            0.
        };
        #[cfg(any(windows, target_os = "macos"))]
        let resizing_browser = self
            .resize
            .as_ref()
            .is_some_and(|resize| resize.edge == PanelEdge::Browser);
        let horizontal = self.horizontal
            || window.viewport_size().width - px(browser_width)
                < px(self.library_panel_width + self.player_panel_width + 350.);
        let reserved_width = browser_width
            + self.library_panel_width
            + if horizontal {
                0.
            } else {
                self.player_panel_width
            };
        #[cfg(any(windows, target_os = "macos"))]
        if let Some(browser) = &self.browser {
            browser.clone().update(cx, |view, cx| {
                view.set_visible(
                    self.editor.is_none() && !self.show_equalizer && !resizing_browser,
                    cx,
                )
            });
        }
        let zoom_keys = {
            let radio = cx.entity();
            canvas(
                |_, _, _| {},
                move |_, _, window, _| {
                    let radio = radio.clone();
                    window.on_key_event(move |event: &KeyDownEvent, phase, _, cx| {
                        if phase != DispatchPhase::Capture {
                            return;
                        }
                        let keystroke = &event.keystroke;
                        if !(keystroke.modifiers.control || keystroke.modifiers.platform) {
                            return;
                        }
                        let direction = match keystroke.key.as_str() {
                            "=" | "+" | "plus" | "add" => Some(Some(1)),
                            "-" | "minus" | "subtract" => Some(Some(-1)),
                            "0" | "numpad0" => Some(None),
                            _ => None,
                        };
                        if let Some(direction) = direction {
                            radio.update(cx, |this, cx| this.zoom(direction, cx));
                            cx.stop_propagation();
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        };
        div()
            .child(zoom_keys)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                let keystroke = &event.keystroke;
                if !(keystroke.modifiers.control || keystroke.modifiers.platform) {
                    return;
                }
                match keystroke.key.as_str() {
                    "=" | "+" | "plus" => this.zoom(Some(1), cx),
                    "-" | "minus" => this.zoom(Some(-1), cx),
                    "0" => this.zoom(None, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }))
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
                if event.modifiers.control {
                    let up = match event.delta {
                        ScrollDelta::Pixels(delta) => f32::from(delta.y) > 0.,
                        ScrollDelta::Lines(delta) => delta.y > 0.,
                    };
                    this.zoom(Some(if up { 1 } else { -1 }), cx);
                    cx.stop_propagation();
                }
            }))
            .on_mouse_move(cx.listener(|this, event, _, cx| this.resize_move(event, cx)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.resize_end(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.resize_end(cx)),
            )
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .bg(self.palette.primary)
            .text_color(self.palette.text)
            .font_family("Manrope")
            .text_sm()
            .when(custom_titlebar, |root| root.child(self.titlebar(window.is_maximized(), cx)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(cx))
                    .child(self.resize_handle(PanelEdge::Library, cx))
                    .when(self.view == View::Settings, |row| {
                        row.child(settings::render(self, cx))
                    })
                    .when(self.view == View::History, |row| {
                        row.child(history::render(self, cx))
                    })
                    .when(
                        !matches!(self.view, View::Settings | View::History),
                        |row| {
                            row.child(self.station_list(
                                window.viewport_size().width - px(reserved_width),
                                cx,
                            ))
                        },
                    )
                    .children(self.browser_panel(cx))
                    .when(!horizontal, |row| {
                        row.child(self.resize_handle(PanelEdge::Player, cx)).child(
                            player_ui::render(self, horizontal, window.viewport_size().height, cx),
                        )
                    }),
            )
            .when(horizontal, |root| {
                root.child(player_ui::render(
                    self,
                    horizontal,
                    window.viewport_size().height,
                    cx,
                ))
            })
            .children(
                self.show_equalizer
                    .then(|| player_ui::equalizer_overlay(self, cx)),
            )
            .children(self.editor.as_ref().map(|editor| editor.render(self, cx)))
            .children(self.add_choice_modal(cx))
            .children(database::view(self, window, browser_width, cx))
            .children(database::confirm(self, cx))
            .children(quick_image::view(self, cx))
            .children(badges::popup(self, cx))
            .children(history::identify_modal(self, cx).map(|modal| {
                // Drawn over the player only: the side panel, or the bottom bar.
                let (titlebar, panel) = (if custom_titlebar { 38. } else { 0. }, self.player_panel_width);
                if horizontal {
                    div().absolute().left_0().right(px(browser_width)).top(px(titlebar)).bottom(px(100.)).child(modal)
                } else {
                    div().absolute().right_0().top(px(titlebar)).bottom_0().w(px(panel)).child(modal)
                }
            }))
            .when(
                cfg!(target_os = "linux") && custom_titlebar && !window.is_maximized(),
                |root| root.children(self.window_edges()),
            )
            .children(about::whats_new(self, window.viewport_size().height, cx))
            .child({
                let has_station = self.selected.is_some();
                let right = browser_width
                    + if has_station && !horizontal {
                        self.player_panel_width + 24.
                    } else if browser_width > 0. {
                        16.
                    } else {
                        24.
                    };
                let bottom = if has_station && horizontal { 116. } else { 24. };
                toast::overlay(self, right, bottom, cx)
            })
    }
}

#[cfg(target_os = "macos")]
fn report_missing_metal() {
    let texts = shared::translations(None);
    let message = texts["app"]["noMetal"].as_str().unwrap_or_default();
    tracing::error!("{message}");
    let script = "on run argv
display alert \"Radiocove\" message (item 1 of argv) as critical
end run";
    let _ = std::process::Command::new("/usr/bin/osascript")
        .args(["-e", script, message])
        .status();
}

fn main() -> anyhow::Result<()> {
    #[cfg(target_os = "linux")]
    if image_search::helper::run_if_requested() {
        return Ok(());
    }
    // Wayland cannot place or hide windows, which the tray needs, so prefer XWayland.
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty()) {
        std::env::remove_var("WAYLAND_DISPLAY");
    }
    tracing_subscriber::fmt::init();
    update::remember_executable();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(6)
        .thread_name("radiocove-io")
        .enable_all()
        .build()?;
    let handle = runtime.handle().clone();
    let (show_requested, show_requests) = async_channel::unbounded();
    if !instance::acquire(&handle, show_requested) {
        return Ok(());
    }
    // GPUI exits without a word when there is no Metal device, as in most virtual machines.
    #[cfg(target_os = "macos")]
    if metal::Device::all().is_empty() {
        report_missing_metal();
        std::process::exit(1);
    }
    let data = shared::data_directory().unwrap_or_else(|| PathBuf::from("."));
    let existing_install = data.join("settings.json").exists();
    #[cfg(windows)]
    {
        // Names the app in media controls and groups it with the installer's shortcut.
        if !about::packaged() {
            #[link(name = "shell32")]
            extern "system" {
                fn SetCurrentProcessExplicitAppUserModelID(id: *const u16) -> i32;
            }
            let id: Vec<u16> = shared::APP_ID.encode_utf16().chain([0]).collect();
            unsafe { SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
        }
    }
    let artwork_client = Arc::new(artwork::ArtworkClient::new(handle.clone())?);
    let (thumb_changed, thumb_events) = async_channel::unbounded();
    thumbs::init(handle.clone(), artwork_client.clone(), thumb_changed);
    let application = Application::new()
        .with_assets(visuals::Icons)
        .with_http_client(artwork_client.clone());
    application.run(move |cx: &mut App| {
        gpui_component::init(cx);
        // Linux's text stack ignores variable font weights.
        #[cfg(target_os = "linux")]
        let fonts: Vec<std::borrow::Cow<'static, [u8]>> = vec![
            include_bytes!("../assets/fonts/Manrope-Regular.ttf").as_slice().into(),
            include_bytes!("../assets/fonts/Manrope-Medium.ttf").as_slice().into(),
            include_bytes!("../assets/fonts/Manrope-SemiBold.ttf").as_slice().into(),
            include_bytes!("../assets/fonts/Manrope-Bold.ttf").as_slice().into(),
            include_bytes!("../assets/fonts/Manrope-ExtraBold.ttf").as_slice().into(),
        ];
        #[cfg(not(target_os = "linux"))]
        let fonts = vec![std::borrow::Cow::Borrowed(
            include_bytes!("../assets/fonts/Manrope.ttf").as_slice(),
        )];
        cx.text_system()
            .add_fonts(fonts)
            .expect("load shared Manrope font");
        #[cfg(target_os = "linux")]
        x11::register_desktop_entry();
        let bounds = Bounds::centered(None, size(px(1100.), px(700.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(760.), px(460.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Radiocove".into()),
                    appears_transparent: cfg!(any(windows, target_os = "macos")),
                    traffic_light_position: cfg!(target_os = "macos")
                        .then(|| point(gpui::px(12.), gpui::px(12.))),
                }),
                window_decorations: cfg!(target_os = "linux").then_some(WindowDecorations::Client),
                #[cfg(target_os = "linux")]
                app_id: Some(x11::APP_ID.into()),
                ..Default::default()
            },
            |window, cx| {
                let view = cx.new(|cx: &mut Context<Radio>| {
                    let (commands, events) = playback::spawn(&handle);
                    let desktop = desktop::Desktop::new(window, cx);
                    let store = shared::library();
                    let (mut library, library_error) = match store.read() {
                        Ok(library) => (library, None),
                        Err(error) => (Vec::new(), Some(error.to_string())),
                    };
                    library.sort_by_key(|station| station.all_index);
                    cx.spawn(async move |this, cx| {
                        while thumb_events.recv().await.is_ok() {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(60))
                                .await;
                            while thumb_events.try_recv().is_ok() {}
                            if this.update(cx, |_, cx| cx.notify()).is_err() {
                                break;
                            }
                        }
                    })
                    .detach();
                    cx.spawn(async move |this, cx| {
                        while let Ok((session, event)) = events.recv().await {
                            if this
                                .update(cx, |this, cx| {
                                    if this.session != session {
                                        return;
                                    }
                                    match event {
                                        PlaybackEvent::Status(status) => {
                                            this.status = status;
                                            if status == PlaybackStatus::Playing {
                                                this.playback_error = None;
                                            }
                                        }
                                        PlaybackEvent::Metadata(metadata) => {
                                            this.station_url = metadata.icy_url.filter(|url| {
                                                url::Url::parse(url).is_ok_and(|uri| {
                                                    matches!(uri.scheme(), "http" | "https")
                                                })
                                            });
                                            this.listeners = metadata.icy_listeners;
                                            this.stream_bitrate = metadata.icy_br;
                                            this.update_metadata(metadata.title, cx);
                                        }
                                        PlaybackEvent::Error(error) => {
                                            this.playback_error = Some(error)
                                        }
                                    }
                                    this.sync_desktop();
                                    cx.notify();
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    })
                    .detach();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_millis(800))
                            .await;
                        let _ = this.update(cx, |radio, cx| {
                            about::announce_changes(radio, existing_install, cx)
                        });
                    })
                    .detach();
                    cx.spawn(async move |this, cx| {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(8))
                            .await;
                        let _ = this.update(cx, |radio, cx| {
                            if radio.settings.auto_update {
                                about::check(radio, true, cx);
                            }
                        });
                    })
                    .detach();
                    cx.spawn(async move |this, cx| loop {
                        cx.background_executor()
                            .timer(std::time::Duration::from_secs(2))
                            .await;
                        let Ok(device_check) = this.update(cx, |radio, cx| {
                            history::auto_tick(radio, cx);
                            (radio.settings.output_device.is_none()
                                && radio.status == PlaybackStatus::Playing)
                                .then(|| {
                                    (
                                        radio.session,
                                        radio.runtime.spawn_blocking(
                                            crate::backend::player::default_audio_device,
                                        ),
                                    )
                                })
                        }) else {
                            break;
                        };
                        if let Some((session, device_check)) = device_check {
                            if let Ok(Some(device)) = device_check.await {
                                if this
                                    .update(cx, |radio, cx| {
                                        if radio.session == session
                                            && radio.settings.output_device.is_none()
                                        {
                                            let changed = radio
                                                .default_device
                                                .replace(device.clone())
                                                .is_some_and(|old| old != device);
                                            if changed {
                                                radio.restart_playback(cx);
                                            }
                                        }
                                    })
                                    .is_err()
                                {
                                    break;
                                }
                            }
                        }
                    })
                    .detach();
                    let settings = Settings::load(
                        &shared::data_directory().unwrap_or_else(|| PathBuf::from(".")),
                    );
                    let text_scale = ui::system_text_scale();
                    ui::set(text_scale * settings.ui_zoom.unwrap_or(1.));
                    let palette = Palette::apply(
                        settings.theme.as_deref(),
                        settings.accent_color.as_deref(),
                        settings.mix_accent,
                        window.appearance(),
                        cx,
                    );
                    let initial_station = settings
                        .last_url
                        .as_deref()
                        .and_then(|url| library.iter().find(|station| station.url_resolved == url))
                        .cloned();
                    let volume = settings.volume.clamp(0.0, 1.0);
                    let volume_slider = cx.new(|_| {
                        SliderState::new()
                            .min(0.)
                            .max(1.)
                            .step(0.01)
                            .default_value(volume)
                    });
                    let sliders = sliders::Sliders::new(&settings, cx);
                    let volume_subscription = cx.subscribe(&volume_slider, |this, _, event, cx| {
                        if let SliderEvent::Change(SliderValue::Single(value)) = event {
                            this.set_volume(*value, cx);
                        }
                    });
                    let horizontal = settings.player_horizontal;
                    let library_panel_width = settings
                        .library_panel_width
                        .unwrap_or(220.)
                        .clamp(175., 340.);
                    let player_panel_width = settings
                        .player_panel_width
                        .unwrap_or(260.)
                        .clamp(220., 380.);
                    let browser_panel_width = settings
                        .browser_panel_width
                        .unwrap_or(400.)
                        .clamp(300., 900.);
                    let translations = shared::translations(settings.language.as_deref());
                    let search_hint = translations["sidebar"]["searchRadio"]
                        .as_str()
                        .unwrap_or("Search radio...");
                    let search = cx
                        .new(|cx| InputState::new(window, cx).placeholder(search_hint.to_owned()));
                    let search_subscription =
                        cx.subscribe(&search, |_, _, event, cx| {
                            if let InputEvent::Change = event {
                                cx.notify();
                            }
                        });
                    let mut radio = Radio {
                        palette,
                        logo: Arc::new(Image::from_bytes(
                            ImageFormat::Png,
                            include_bytes!("../assets/app/128x128.png").to_vec(),
                        )),
                        translations,
                        settings,
                        desktop,
                        mini: None,
                        settings_error: None,
                        settings_page: settings::Page::General,
                        confirming_reset: false,
                        audio_devices: Vec::new(),
                        default_device: None,
                        history: history::History::default(),
                        backup: backups::Backup::default(),
                        browser: None,
                        view: View::Library,
                        expanded: None,
                        filter: None,
                        library,
                        store,
                        editor: None,
                        database: None,
                        database_confirm: false,
                        library_error,
                        search,
                        _search_subscription: search_subscription,
                        station_scroll: UniformListScrollHandle::new(),
                        selected: initial_station,
                        status: PlaybackStatus::Stopped,
                        track: None,
                        enriched: None,
                        station_url: None,
                        stream_bitrate: None,
                        motion: player_motion::PlayerMotion::default(),
                        artwork_client: artwork_client.clone(),
                        show_equalizer: false,
                        toasts: Default::default(),
                        about: Default::default(),
                        quick_image: None,
                        add_choice: false,
                        add_hover: false,
                        choice_hover: None,
                        text_scale,
                        tag_popup: None,
                        sliders,
                        open_select: None,
                        select_bounds: Default::default(),
                        window_height: px(700.),
                        select_closed: None,
                        listeners: None,
                        playback_error: None,
                        session: 0,
                        volume,
                        volume_slider,
                        _volume_subscription: volume_subscription,
                        volume_save: None,
                        unmuted_volume: if volume > 0.0 { volume } else { 0.8 },
                        horizontal,
                        library_panel_width,
                        player_panel_width,
                        browser_panel_width,
                        resize: None,
                        runtime: handle.clone(),
                        commands,
                    };
                    radio.request_player_image(true, cx);
                    radio
                });
                // Fill the native tray menu before the first playback change.
                #[cfg(any(target_os = "macos", target_os = "linux"))]
                view.update(cx, |radio, _| radio.sync_desktop());

                // GPUI on X11 ignores the title option, and the tray code finds the window by it.
                #[cfg(target_os = "linux")]
                window.set_window_title("Radiocove");

                let main = window.window_handle();
                let shown = view.downgrade();
                cx.spawn(async move |cx| {
                    while show_requests.recv().await.is_ok() {
                        let _ = main.update(cx, |_, window, cx| {
                            if let Some(radio) = shown.upgrade() {
                                radio.update(cx, |radio, cx| radio.desktop.reveal(window, cx));
                            }
                        });
                    }
                })
                .detach();

                let radio = view.downgrade();
                window.on_window_should_close(cx, move |_, cx| {
                    radio.upgrade().is_none_or(|radio| {
                        let radio = radio.read(cx);
                        !radio.settings.close_to_tray || !radio.desktop.hide(cx)
                    })
                });
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
        .expect("open Radiocove window");
        cx.activate(true);
    });
    Ok(())
}
