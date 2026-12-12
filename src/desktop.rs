use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use crate::backend::player::types::PlaybackStatus;
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};

use crate::Radio;

#[cfg_attr(target_os = "linux", allow(dead_code))]
enum Event {
    Show,
    /// Tray double click: hide the window when it is showing, else show it.
    ToggleMain,
    /// Tray click with the icon rectangle (x, y, width, height) in physical pixels.
    Tray(Option<(f32, f32, f32, f32)>),
    /// Tray icon right click: the themed menu at the cursor.
    Menu((f32, f32)),
    Quit,
    Volume(f32),
    Media(MediaControlEvent),
}

pub struct Desktop {
    hwnd: Option<isize>,
    media: Option<MediaControls>,
    presence: std::sync::mpsc::Sender<Presence>,
    #[cfg(any(windows, target_os = "macos"))]
    _tray: Option<tray_icon::TrayIcon>,
    #[cfg(target_os = "linux")]
    linux_tray: Option<tokio::sync::mpsc::UnboundedSender<linux::Labels>>,
}

struct Presence {
    enabled: bool,
    station: Option<String>,
    title: Option<String>,
    art: Option<String>,
    album: Option<String>,
}

impl Desktop {
    pub fn new(window: &Window, cx: &mut Context<Radio>) -> Self {
        // Only Windows needs it, and GPUI's X11 window panics when asked.
        #[cfg(windows)]
        let hwnd = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            HasWindowHandle::window_handle(window)
                .ok()
                .and_then(|handle| match handle.as_raw() {
                    RawWindowHandle::Win32(handle) => Some(handle.hwnd.get()),
                    _ => None,
                })
        };
        #[cfg(not(windows))]
        let hwnd: Option<isize> = None;

        let (sender, events) = async_channel::unbounded();
        let media = MediaControls::new(PlatformConfig {
            dbus_name: "radiocove",
            display_name: "Radiocove",
            hwnd: hwnd.map(|handle| handle as *mut std::ffi::c_void),
        })
        .ok()
        .and_then(|mut media| {
            let sender = sender.clone();
            media
                .attach(move |event| {
                    let _ = sender.try_send(Event::Media(event));
                })
                .ok()?;
            Some(media)
        });

        #[cfg(any(windows, target_os = "macos"))]
        let tray = make_tray(sender.clone());

        #[cfg(target_os = "linux")]
        let linux_tray = linux::start(sender.clone());

        #[cfg(windows)]
        if let Some(hwnd) = hwnd {
            let sender = sender.clone();
            crate::backend::thumbbar::setup_thumb_buttons(hwnd, move |action| {
                let event = match action {
                    "previous" => MediaControlEvent::Previous,
                    "next" => MediaControlEvent::Next,
                    "pause" => MediaControlEvent::Pause,
                    _ => MediaControlEvent::Toggle,
                };
                let _ = sender.try_send(Event::Media(event));
            });
        }

        let main = window.window_handle();
        cx.spawn(async move |this, cx| {
            while let Ok(event) = events.recv().await {
                if this
                    .update(cx, |radio, cx| match event {
                        Event::Quit => cx.quit(),
                        Event::Volume(value) => radio.set_volume(value, cx),
                        Event::Show => {
                            let _ = main.update(cx, |_, window, cx| show(window, hwnd, cx));
                        }
                        Event::ToggleMain => {
                            let _ = main.update(cx, |_, window, cx| toggle_main(window, hwnd, cx));
                        }
                        Event::Tray(anchor) => TrayPopup::request(anchor, false, main, hwnd, cx),
                        Event::Menu((x, y)) => {
                            TrayPopup::request(Some((x, y, 0., 0.)), true, main, hwnd, cx)
                        }
                        Event::Media(MediaControlEvent::Next) => radio.media_step(1, cx),
                        Event::Media(MediaControlEvent::Previous) => radio.media_step(-1, cx),
                        Event::Media(MediaControlEvent::Toggle) => radio.toggle(cx),
                        Event::Media(MediaControlEvent::Play)
                            if radio.status != PlaybackStatus::Playing =>
                        {
                            radio.toggle(cx)
                        }
                        Event::Media(MediaControlEvent::Pause)
                            if radio.status == PlaybackStatus::Playing =>
                        {
                            radio.toggle(cx)
                        }
                        Event::Media(MediaControlEvent::Stop) => radio.stop(cx),
                        _ => {}
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        let (presence, presence_events) = std::sync::mpsc::channel::<Presence>();
        std::thread::spawn(move || {
            let discord = crate::backend::discord::DiscordRpc::new(false, env!("CARGO_PKG_VERSION"));
            while let Ok(event) = presence_events.recv() {
                if discord.is_enabled() != event.enabled {
                    discord.set_enabled(event.enabled);
                }
                if let Some(station) = event.station {
                    discord.update_presence(
                        &station,
                        event.title.as_deref(),
                        event.art.as_deref(),
                        event.album.as_deref(),
                    );
                } else {
                    discord.clear_presence();
                }
            }
        });
        Self {
            hwnd,
            media,
            presence,
            #[cfg(any(windows, target_os = "macos"))]
            _tray: tray,
            #[cfg(target_os = "linux")]
            linux_tray,
        }
    }

    /// Brings the main window back from the tray or behind other windows.
    pub fn reveal(&self, window: &Window, cx: &mut App) {
        show(window, self.hwnd, cx);
    }

    /// GPUI's `zoom_window` only ever maximizes on Windows.
    pub fn toggle_maximize(&self, window: &mut Window) {
        #[cfg(windows)]
        if let Some(hwnd) = self.hwnd.filter(|_| window.is_maximized()) {
            use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_RESTORE};
            unsafe {
                ShowWindowAsync(hwnd as _, SW_RESTORE);
            }
            return;
        }
        window.zoom_window();
    }

    pub fn hide(&self, cx: &App) -> bool {
        #[cfg(windows)]
        if self._tray.is_some() {
            if let Some(hwnd) = self.hwnd {
                use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
                // The HWND belongs to the current window on this UI thread.
                unsafe {
                    ShowWindow(hwnd as _, SW_HIDE);
                }
                trim_memory();
                return true;
            }
        }
        #[cfg(target_os = "macos")]
        if self._tray.is_some() {
            // No dock icon while the app lives in the tray.
            set_dock_visible(false);
            cx.hide();
            return true;
        }
        #[cfg(target_os = "linux")]
        if linux::ready() && crate::x11::hide() {
            trim_memory();
            return true;
        }
        let _ = cx;
        false
    }

    pub fn presence(
        &self,
        enabled: bool,
        state: PlaybackStatus,
        station: Option<&crate::backend::stations::Station>,
        title: Option<&str>,
        art: Option<&serde_json::Value>,
    ) {
        let station = station.filter(|_| {
            matches!(
                state,
                PlaybackStatus::Playing | PlaybackStatus::Connecting | PlaybackStatus::Reconnecting
            )
        });
        let _ = self.presence.send(Presence {
            enabled,
            station: station.map(|station| station.name.clone()),
            title: title.map(str::to_owned),
            art: art.and_then(|art| art["cover"].as_str()).map(str::to_owned),
            album: art.and_then(|art| art["album"].as_str()).map(str::to_owned),
        });
    }

    /// Rebuilds the native macOS tray menu with the current state.
    #[cfg(target_os = "macos")]
    pub fn menu(
        &self,
        text: impl Fn(&str, &'static str) -> String,
        status: PlaybackStatus,
        station: Option<&str>,
        track: Option<&str>,
    ) {
        if let Some(tray) = &self._tray {
            if let Some(menu) = build_menu(text, status, station, track) {
                tray.set_menu(Some(Box::new(menu)));
            }
        }
    }

    #[cfg(target_os = "linux")]
    pub fn menu(
        &self,
        text: impl Fn(&str, &'static str) -> String,
        status: PlaybackStatus,
        station: Option<&str>,
        track: Option<&str>,
    ) {
        if let Some(tray) = &self.linux_tray {
            let _ = tray.send(linux::labels(text, status, station, track));
        }
    }

    pub fn sync(&mut self, status: PlaybackStatus, station: Option<&str>, track: Option<&str>) {
        #[cfg(windows)]
        crate::backend::thumbbar::set_playing(matches!(
            status,
            PlaybackStatus::Playing | PlaybackStatus::Connecting | PlaybackStatus::Reconnecting
        ));
        if let Some(media) = &mut self.media {
            let playback = match status {
                PlaybackStatus::Connecting
                | PlaybackStatus::Playing
                | PlaybackStatus::Reconnecting => MediaPlayback::Playing { progress: None },
                PlaybackStatus::Paused => MediaPlayback::Paused { progress: None },
                _ => MediaPlayback::Stopped,
            };
            let _ = media.set_metadata(MediaMetadata {
                title: track.or(station),
                artist: station,
                ..Default::default()
            });
            let _ = media.set_playback(playback);
        }
    }
}

/// Regular shows the dock icon, Accessory removes it.
#[cfg(target_os = "macos")]
fn set_dock_visible(visible: bool) {
    use objc::{class, msg_send, runtime::Object, sel, sel_impl};
    // NSApplicationActivationPolicyRegular = 0, ...Accessory = 1
    unsafe {
        let app: *mut Object = msg_send![class!(NSApplication), sharedApplication];
        let _: objc::runtime::BOOL = msg_send![app, setActivationPolicy: if visible { 0isize } else { 1isize }];
    }
}

fn toggle_main(window: &Window, hwnd: Option<isize>, cx: &mut App) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            IsIconic, IsWindowVisible, ShowWindow, SW_HIDE,
        };
        let showing = unsafe { IsWindowVisible(hwnd as _) != 0 && IsIconic(hwnd as _) == 0 };
        if showing {
            unsafe {
                ShowWindow(hwnd as _, SW_HIDE);
            }
            trim_memory();
            return;
        }
    }
    #[cfg(target_os = "macos")]
    if window.is_window_active() {
        set_dock_visible(false);
        cx.hide();
        return;
    }
    show(window, hwnd, cx);
}

fn show(window: &Window, hwnd: Option<isize>, cx: &mut App) {
    #[cfg(windows)]
    if let Some(hwnd) = hwnd {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindowAsync, SW_RESTORE};
        // A synchronous show paints while the app is borrowed, and GPUI drops that frame's callbacks.
        unsafe {
            ShowWindowAsync(hwnd as _, SW_RESTORE);
        }
    }
    let _ = hwnd;
    #[cfg(target_os = "macos")]
    set_dock_visible(true);
    #[cfg(target_os = "linux")]
    crate::x11::show();
    window.activate_window();
    cx.activate(true);
}

/// Native tray menu: now playing, transport, volume, window commands.
#[cfg(any(windows, target_os = "macos"))]
#[cfg_attr(windows, allow(dead_code))]
fn build_menu(
    text: impl Fn(&str, &'static str) -> String,
    status: PlaybackStatus,
    station: Option<&str>,
    track: Option<&str>,
) -> Option<tray_icon::menu::Menu> {
    use tray_icon::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
    let playing = matches!(
        status,
        PlaybackStatus::Playing | PlaybackStatus::Connecting | PlaybackStatus::Reconnecting
    );
    let name = station.filter(|name| !name.trim().is_empty());
    let info = match (name, track.filter(|track| !track.trim().is_empty())) {
        (Some(name), Some(track)) => {
            let mut line = format!("{name} - {track}");
            if line.chars().count() > 36 {
                line = line.chars().take(33).collect::<String>() + "...";
            }
            format!("\u{1F4FB} {line}")
        }
        (Some(name), None) => format!("\u{1F4FB} {name}"),
        _ => "Radiocove".to_owned(),
    };
    let state = match status {
        _ if playing => format!("\u{2728} {}", text("playing", "Currently Playing")),
        PlaybackStatus::Paused => format!("\u{23F8} {}", text("paused", "Paused")),
        _ => format!("\u{23F9} {}", text("stopped", "Stopped")),
    };
    let toggle = if playing {
        format!("\u{23F8} {}", text("pause", "Pause"))
    } else {
        format!("\u{25B6} {}", text("play", "Play"))
    };
    let item = |id: &str, label: String, enabled: bool| MenuItem::with_id(id, label, enabled, None);
    let volume = Submenu::new(format!("\u{1F50A} {}", text("volume", "Volume")), true);
    for (id, label) in [
        ("vol_0", text("mute", "Mute (0%)")),
        ("vol_20", "20%".to_owned()),
        ("vol_50", "50%".to_owned()),
        ("vol_80", "80%".to_owned()),
        ("vol_100", "100%".to_owned()),
    ] {
        volume.append(&item(id, label, true)).ok()?;
    }
    let menu = Menu::new();
    menu.append(&item("info", info, false)).ok()?;
    menu.append(&item("status", state, false)).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&item("play_pause", toggle, true)).ok()?;
    menu.append(&item("next", format!("\u{23ED} {}", text("next", "Next Station")), true)).ok()?;
    menu.append(&item("prev", format!("\u{23EE} {}", text("prev", "Prev Station")), true)).ok()?;
    menu.append(&volume).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&item("mini", text("miniPlayer", "Show Mini Player"), true)).ok()?;
    menu.append(&item("show", text("mainWindow", "Show Main Window"), true)).ok()?;
    menu.append(&item("quit", text("quit", "Quit"), true)).ok()?;
    Some(menu)
}

#[cfg(any(windows, target_os = "macos"))]
fn make_tray(sender: async_channel::Sender<Event>) -> Option<tray_icon::TrayIcon> {
    use tray_icon::{
        menu::MenuEvent,
        Icon, MouseButtonState, TrayIconBuilder, TrayIconEvent,
    };
    let image = image::load_from_memory(include_bytes!("../assets/app/32x32.png"))
        .ok()?
        .into_rgba8();
    let (width, height) = image.dimensions();
    let icon = Icon::from_rgba(image.into_raw(), width, height).ok()?;
    let builder = TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip("Radiocove");
    // Windows gets the app's own themed menu instead of the native one.
    #[cfg(target_os = "macos")]
    let builder = {
        let menu = build_menu(|_, fallback| fallback.to_owned(), PlaybackStatus::Stopped, None, None);
        builder
            .with_menu(Box::new(menu?))
            .with_menu_on_left_click(false)
    };
    let tray = builder.build().ok()?;
    let menu_sender = sender.clone();
    MenuEvent::set_event_handler(Some(move |event: MenuEvent| {
        let command = match event.id().as_ref() {
            "show" => Event::Show,
            "mini" => Event::Tray(None),
            "toggle" | "play_pause" => Event::Media(MediaControlEvent::Toggle),
            "next" => Event::Media(MediaControlEvent::Next),
            "prev" => Event::Media(MediaControlEvent::Previous),
            "vol_0" => Event::Volume(0.),
            "vol_20" => Event::Volume(0.2),
            "vol_50" => Event::Volume(0.5),
            "vol_80" => Event::Volume(0.8),
            "vol_100" => Event::Volume(1.),
            "quit" => Event::Quit,
            _ => return,
        };
        let _ = menu_sender.try_send(command);
    }));
    TrayIconEvent::set_event_handler(Some(move |event| {
        match event {
            TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: MouseButtonState::Up,
                rect,
                ..
            } => {
                let _ = sender.try_send(Event::Tray(Some((
                    rect.position.x as f32,
                    rect.position.y as f32,
                    rect.size.width as f32,
                    rect.size.height as f32,
                ))));
            }
            #[cfg(windows)]
            TrayIconEvent::Click {
                button: tray_icon::MouseButton::Right,
                button_state: MouseButtonState::Up,
                position,
                ..
            } => {
                let _ = sender.try_send(Event::Menu((position.x as f32, position.y as f32)));
            }
            TrayIconEvent::DoubleClick {
                button: tray_icon::MouseButton::Left,
                ..
            } => {
                let _ = sender.try_send(Event::ToggleMain);
            }
            _ => {}
        }
    }));
    Some(tray)
}

pub struct Mini {
    radio: Entity<Radio>,
    _subscription: Subscription,
}

impl Mini {
    pub fn request(cx: &mut Context<Radio>) {
        let radio = cx.entity();
        cx.defer(move |cx| Self::open(radio, cx));
    }

    pub fn open(radio: Entity<Radio>, cx: &mut App) {
        // Reuse an already open mini player when the tray icon is clicked again.
        if let Some(existing) = radio.read(cx).mini {
            if existing
                .update(cx, |_, window, cx| show(window, None, cx))
                .is_ok()
            {
                return;
            }
        }

        let bounds = Bounds::centered(None, size(px(380.), px(182.)), cx);
        if let Ok(window) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Radiocove Mini Player".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx: &mut Context<Self>| {
                    let subscription = cx.observe(&radio, |_, _, cx| cx.notify());
                    Self {
                        radio: radio.clone(),
                        _subscription: subscription,
                    }
                })
            },
        ) {
            radio.update(cx, |radio, _| radio.mini = Some(window));
        }
    }
}

impl Render for Mini {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let radio = self.radio.read(cx);
        let p = &radio.palette;
        let name = radio
            .selected
            .as_ref()
            .map(|station| station.name.clone().into())
            .unwrap_or_else(|| radio.label("playing", "selectRadio", "Select a radio"));
        let pause = radio.status == PlaybackStatus::Playing;
        let controls = [
            ("previous", "\u{25c0}", -1isize),
            ("toggle", if pause { "\u{2161}" } else { "\u{25b6}" }, 0),
            ("next", "\u{25b6}", 1),
        ];
        div()
            .size_full()
            .flex()
            .flex_col()
            .p_3()
            .gap_2()
            .bg(p.secondary)
            .text_color(p.text)
            .font_family("Manrope")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(radio.artwork(radio.selected.as_ref(), 52., false))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .child(div().font_weight(FontWeight::BOLD).truncate().child(name))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(p.muted)
                                    .truncate()
                                    .child(radio.track.clone().unwrap_or_default()),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .children(controls.into_iter().map(|(id, symbol, step)| {
                        let main = self.radio.clone();
                        radio
                            .control(id, symbol, step == 0)
                            .on_click(move |_, _, cx| {
                                main.update(cx, |radio, cx| {
                                    if step == 0 {
                                        radio.toggle(cx);
                                    } else {
                                        radio.media_step(step, cx);
                                    }
                                });
                            })
                    })),
            )
    }
}

thread_local! {
    static TRAY: std::cell::RefCell<Option<AnyWindowHandle>> = const { std::cell::RefCell::new(None) };
    static TRAY_CLOSED: std::cell::Cell<Option<std::time::Instant>> = const { std::cell::Cell::new(None) };
}

pub struct TrayPopup {
    radio: Entity<Radio>,
    main: AnyWindowHandle,
    hwnd: Option<isize>,
    seen_active: bool,
    menu: bool,
    _activation: Option<Subscription>,
}

impl TrayPopup {
    const WIDTH: f32 = 320.;
    const HEIGHT: f32 = 88.;
    const MENU_WIDTH: f32 = 196.;
    const MENU_HEIGHT: f32 = 8. + 2. + 22. + 28. + 24. + 7. + 3. * 26.;

    pub fn request(
        anchor: Option<(f32, f32, f32, f32)>,
        menu: bool,
        main: AnyWindowHandle,
        hwnd: Option<isize>,
        cx: &mut Context<Radio>,
    ) {
        let radio = cx.entity();
        cx.defer(move |cx| Self::toggle(radio, anchor, menu, main, hwnd, cx));
    }

    fn toggle(
        radio: Entity<Radio>,
        anchor: Option<(f32, f32, f32, f32)>,
        menu: bool,
        main: AnyWindowHandle,
        hwnd: Option<isize>,
        cx: &mut App,
    ) {
        // The click that deactivated (and closed) the popup must not reopen it.
        if TRAY_CLOSED
            .get()
            .is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(300))
        {
            return;
        }
        if let Some(open) = TRAY.with(|tray| tray.borrow_mut().take()) {
            if open.update(cx, |_, window, _| window.remove_window()).is_ok() {
                return;
            }
        }

        let display = cx.primary_display();
        let screen = display.as_ref().map(|display| display.bounds()).unwrap_or_else(|| {
            Bounds::new(point(gpui::px(0.), gpui::px(0.)), size(gpui::px(1920.), gpui::px(1080.)))
        });
        // The content is drawn with the UI scale, so the window must be as big.
        let (base_w, base_h) = if menu {
            (Self::MENU_WIDTH, Self::MENU_HEIGHT)
        } else {
            (Self::WIDTH, Self::HEIGHT)
        };
        let (width, height) = (base_w * crate::ui::scale(), base_h * crate::ui::scale());
        #[cfg(windows)]
        let scale = {
            use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN};
            let physical = unsafe { GetSystemMetrics(SM_CXSCREEN) } as f32;
            let logical = f32::from(screen.size.width);
            if physical > 0. && logical > 0. { physical / logical } else { 1. }
        };
        #[cfg(not(windows))]
        let scale = 1.;
        let (screen_x, screen_y) = (f32::from(screen.origin.x), f32::from(screen.origin.y));
        let (screen_w, screen_h) = (f32::from(screen.size.width), f32::from(screen.size.height));
        // The area not covered by the taskbar / menu bar, in the same units.
        #[cfg(windows)]
        let (area_x, area_y, area_w, area_h) = {
            use windows_sys::Win32::{
                Foundation::RECT,
                UI::WindowsAndMessaging::{SystemParametersInfoW, SPI_GETWORKAREA},
            };
            let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            let ok = unsafe {
                SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut rect as *mut _ as *mut _, 0)
            };
            if ok != 0 && rect.right > rect.left && rect.bottom > rect.top {
                (
                    rect.left as f32 / scale,
                    rect.top as f32 / scale,
                    (rect.right - rect.left) as f32 / scale,
                    (rect.bottom - rect.top) as f32 / scale,
                )
            } else {
                (screen_x, screen_y, screen_w, screen_h)
            }
        };
        #[cfg(target_os = "linux")]
        let (area_x, area_y, area_w, area_h) =
            crate::x11::work_area().unwrap_or((screen_x, screen_y, screen_w, screen_h));
        #[cfg(not(any(windows, target_os = "linux")))]
        let (area_x, area_y, area_w, area_h) = (screen_x, screen_y, screen_w, screen_h);
        let gap = 8.;
        let margin = 12.;
        let (mut x, mut y) = match anchor {
            Some((ax, ay, aw, ah)) => {
                let (ax, ay, aw, ah) = (ax / scale, ay / scale, aw / scale, ah / scale);
                let (cx_, cy_) = (ax + aw / 2., ay + ah / 2.);
                // The bar sits on the screen edge nearest to the icon.
                let left = cx_ - screen_x;
                let right = screen_x + screen_w - cx_;
                let top = cy_ - screen_y;
                let bottom = screen_y + screen_h - cy_;
                let nearest = left.min(right).min(top).min(bottom);
                if nearest == right {
                    (ax - width - gap, cy_ - height / 2.)
                } else if nearest == left {
                    (ax + aw + gap, cy_ - height / 2.)
                } else if nearest == top {
                    (cx_ - width / 2., ay + ah + gap)
                } else {
                    (cx_ - width / 2., ay - height - gap)
                }
            }
            // No icon position: under the menu bar on macOS, else above the taskbar.
            #[cfg(target_os = "macos")]
            None => (area_x + area_w - width - margin, area_y + margin),
            // Linux panels can be on either side; the free area tells which.
            #[cfg(target_os = "linux")]
            None => (
                area_x + area_w - width - margin,
                if area_y > screen_y {
                    area_y + margin
                } else {
                    area_y + area_h - height - margin
                },
            ),
            #[cfg(windows)]
            None => (
                area_x + area_w - width - margin,
                area_y + area_h - height - margin,
            ),
        };
        x = x.clamp(area_x + margin, (area_x + area_w - width - margin).max(area_x));
        y = y.clamp(area_y + margin, (area_y + area_h - height - margin).max(area_y));
        let bounds = Bounds::new(
            point(gpui::px(x), gpui::px(y)),
            size(gpui::px(width), gpui::px(height)),
        );

        if let Ok(window) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: None,
                kind: WindowKind::PopUp,
                #[cfg(target_os = "linux")]
                app_id: Some(crate::x11::APP_ID.into()),
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                focus: true,
                show: true,
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx: &mut Context<Self>| {
                    let _ = cx.observe(&radio, |_, _, cx| cx.notify()).detach();
                    let activation = cx.observe_window_activation(window, |this, window, _| {
                        if window.is_window_active() {
                            this.seen_active = true;
                        } else if this.seen_active {
                            TRAY_CLOSED.set(Some(std::time::Instant::now()));
                            TRAY.with(|tray| tray.borrow_mut().take());
                            window.remove_window();
                        }
                    });
                    Self {
                        radio: radio.clone(),
                        main,
                        hwnd,
                        seen_active: false,
                        menu,
                        _activation: Some(activation),
                    }
                })
            },
        ) {
            let handle: AnyWindowHandle = window.into();
            let _ = handle.update(cx, |_, window, _| window.activate_window());
            TRAY.with(|tray| *tray.borrow_mut() = Some(handle));
        }
    }
}

impl TrayPopup {
    fn menu_view(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::visuals::{alpha, icon};
        let radio = self.radio.read(cx);
        let p = &radio.palette;
        let playing = matches!(
            radio.status,
            PlaybackStatus::Playing | PlaybackStatus::Connecting | PlaybackStatus::Reconnecting
        );
        let volume = radio.volume;
        let station = radio.selected.as_ref().map(|station| station.name.clone());
        let info: SharedString = match (&station, radio.track.as_deref().filter(|t| !t.trim().is_empty())) {
            (Some(name), Some(track)) => format!("{name} - {track}").into(),
            (Some(name), None) => name.clone().into(),
            _ => "Radiocove".into(),
        };
        let dot = match radio.status {
            _ if playing => p.accent,
            PlaybackStatus::Paused => p.muted,
            _ => p.subtle,
        };
        let (main, hwnd, owner) = (self.main, self.hwnd, self.radio.clone());
        let item = |id: &'static str,
                    name: &'static str,
                    label: SharedString,
                    danger: bool,
                    action: Box<dyn Fn(&mut Window, &mut App)>| {
            div()
                .id(id)
                .h(px(26.))
                .flex()
                .items_center()
                .gap(px(8.))
                .px(px(8.))
                .rounded(px(8.))
                .cursor_pointer()
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(if danger { p.danger } else { p.text })
                .hover(|style| style.bg(alpha(p.hover, 0.9)))
                .on_click(move |_, window, cx| {
                    action(window, cx);
                    window.remove_window();
                })
                .child(icon(name, 12., if danger { p.danger } else { p.muted }))
                .child(label)
        };
        // Transport buttons keep the menu open, like the mini player.
        let control = |id: &'static str, name: &'static str, size: f32, color: Rgba, action: Box<dyn Fn(&mut App)>| {
            div()
                .id(id)
                .size(px(26.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .hover(|style| style.bg(alpha(p.hover, 0.9)))
                .on_click(move |_, _, cx| action(cx))
                .child(icon(name, size, color))
        };
        let chips = [(0.0f32, None), (0.2, Some("20")), (0.5, Some("50")), (0.8, Some("80")), (1.0, Some("100"))];
        div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(4.))
            .bg(alpha(p.secondary, 0.98))
            .border_1()
            .border_color(alpha(p.border, 0.7))
            .text_color(p.text)
            .font_family("Manrope")
            .overflow_hidden()
            .child(
                div()
                    .h(px(22.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_size(px(11.))
                    .font_weight(FontWeight::BOLD)
                    .child(div().size(px(6.)).flex_shrink_0().rounded_full().bg(dot))
                    .child(div().flex_1().min_w_0().truncate().child(info)),
            )
            .child(
                div()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(2.))
                    .child({
                        let owner = owner.clone();
                        control("prev", "skip-back", 13., p.muted, Box::new(move |cx| {
                            owner.update(cx, |radio, cx| radio.media_step(-1, cx))
                        }))
                    })
                    .child({
                        let owner = owner.clone();
                        control("toggle", if playing { "pause" } else { "play" }, 15., p.text, Box::new(move |cx| {
                            owner.update(cx, |radio, cx| radio.toggle(cx))
                        }))
                    })
                    .child({
                        let owner = owner.clone();
                        control("next", "skip-forward", 13., p.muted, Box::new(move |cx| {
                            owner.update(cx, |radio, cx| radio.media_step(1, cx))
                        }))
                    }),
            )
            .child(
                div()
                    .h(px(28.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(4.))
                    .children(chips.into_iter().map(|(value, text)| {
                        let active = (volume - value).abs() < 0.015;
                        let owner = owner.clone();
                        div()
                            .id(SharedString::from(format!("vol-{}", (value * 100.) as u32)))
                            .min_w(px(28.))
                            .h(px(20.))
                            .px(px(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(6.))
                            .cursor_pointer()
                            .text_size(px(9.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(if active { p.accent } else { p.muted })
                            .bg(if active { alpha(p.accent, 0.15) } else { alpha(p.surface, 0.0) })
                            .hover(|style| style.bg(alpha(p.hover, 0.9)))
                            .on_click(move |_, _, cx| {
                                owner.update(cx, |radio, cx| radio.set_volume(value, cx));
                            })
                            .child(match text {
                                Some(text) => div().child(text).into_any_element(),
                                None => icon("volume-x", 11., if active { p.accent } else { p.muted })
                                    .into_any_element(),
                            })
                    })),
            )
            .child(div().my(px(3.)).mx(px(6.)).h(px(1.)).bg(alpha(p.border, 0.6)))
            .child(item("show", "radio", radio.label("tray", "mainWindow", "Show Main Window"), false, {
                Box::new(move |_, cx| {
                    let _ = main.update(cx, |_, window, cx| show(window, hwnd, cx));
                })
            }))
            .child(item("mini", "music", radio.label("tray", "miniPlayer", "Show Mini Player"), false, {
                let owner = owner.clone();
                Box::new(move |_, cx| {
                    let owner = owner.clone();
                    cx.defer(move |cx| Self::toggle(owner, None, false, main, hwnd, cx));
                })
            }))
            .child(item("quit", "x", radio.label("tray", "quit", "Quit"), true, Box::new(|_, cx| cx.quit())))
            .into_any_element()
    }
}

impl Render for TrayPopup {
    #[allow(refining_impl_trait)]
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.menu {
            return self.menu_view(cx);
        }
        self.player_view(cx)
    }
}

impl TrayPopup {
    fn player_view(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::visuals::icon;
        use gpui_component::slider::Slider;
        let radio = self.radio.read(cx);
        let p = &radio.palette;
        let playing = matches!(
            radio.status,
            PlaybackStatus::Playing | PlaybackStatus::Connecting | PlaybackStatus::Reconnecting
        );
        let station = radio.selected.as_ref().map(|station| station.name.clone());
        let title: SharedString = radio
            .track
            .clone()
            .or_else(|| station.clone())
            .unwrap_or_else(|| "No station playing".to_owned())
            .into();
        let subtitle: SharedString = if radio.track.is_some() {
            station.unwrap_or_default().into()
        } else {
            "Radiocove".into()
        };
        let volume = radio.volume;
        let white = rgba(0xffffffff);
        let dim = rgba(0xffffff99);
        let accent = rgba(0x10b981ff);
        let main = self.radio.clone();
        let (open_main, hwnd) = (self.main, self.hwnd);
        let open = move |window: &mut Window, cx: &mut App| {
            let _ = open_main.update(cx, |_, window, cx| show(window, hwnd, cx));
            window.remove_window();
        };
        let open_cover = open.clone();
        let button = |id: &'static str, name: &'static str, size: f32, color: Rgba, pad: f32| {
            div()
                .id(id)
                .flex()
                .items_center()
                .justify_center()
                .p(px(pad))
                .rounded_full()
                .cursor_pointer()
                .hover(|style| style.bg(rgba(0xffffff1a)))
                .child(icon(name, size, color))
        };
        let _ = p;
        div()
            .size_full()
            .flex()
            .items_center()
            .gap(px(12.))
            .p(px(10.))
            .bg(rgba(0x151519f2))
            .border_1()
            .border_color(rgba(0xffffff14))
            .text_color(white)
            .font_family("Manrope")
            .overflow_hidden()
            .child(
                div()
                    .id("tray-cover")
                    .size(px(60.))
                    .flex_shrink_0()
                    .rounded(px(8.))
                    .overflow_hidden()
                    .cursor_pointer()
                    .on_click(move |_, window, cx| open_cover(window, cx))
                    .child(radio.artwork(radio.selected.as_ref(), 60., false)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_col()
                    .justify_between()
                    .child(
                        div()
                            .id("tray-meta")
                            .cursor_pointer()
                            .pt(px(2.))
                            .on_click(move |_, window, cx| open(window, cx))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(13.))
                                    .line_height(px(16.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(title),
                            )
                            .child(
                                div()
                                    .mt(px(3.))
                                    .truncate()
                                    .text_size(px(11.))
                                    .line_height(px(14.))
                                    .text_color(rgba(0xffffff80))
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.))
                                    .ml(px(-6.))
                                    .child({
                                        let radio = main.clone();
                                        button("tray-prev", "skip-back", 15., dim, 5.)
                                            .on_click(move |_, _, cx| {
                                                radio.update(cx, |radio, cx| radio.media_step(-1, cx))
                                            })
                                    })
                                    .child({
                                        let radio = main.clone();
                                        button(
                                            "tray-toggle",
                                            if playing { "pause" } else { "play" },
                                            17.,
                                            white,
                                            5.,
                                        )
                                        .on_click(move |_, _, cx| {
                                            radio.update(cx, |radio, cx| radio.toggle(cx))
                                        })
                                    })
                                    .child({
                                        let radio = main.clone();
                                        button("tray-next", "skip-forward", 15., dim, 5.)
                                            .on_click(move |_, _, cx| {
                                                radio.update(cx, |radio, cx| radio.media_step(1, cx))
                                            })
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .mr(px(4.))
                                    .child({
                                        let radio = main.clone();
                                        button(
                                            "tray-mute",
                                            if volume <= 0. { "volume-x" } else { "volume-2" },
                                            14.,
                                            if volume <= 0. { accent } else { dim },
                                            4.,
                                        )
                                        .on_click(move |_, window, cx| {
                                            radio.update(cx, |radio, cx| {
                                                radio.toggle_mute(window, cx)
                                            })
                                        })
                                    })
                                    .child(
                                        div()
                                            .w(px(60.))
                                            .h(px(20.))
                                            .relative()
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .child(
                                                div()
                                                    .h(px(4.))
                                                    .w_full()
                                                    .rounded_full()
                                                    .overflow_hidden()
                                                    .bg(rgba(0xffffff26))
                                                    .child(
                                                        div()
                                                            .h_full()
                                                            .w(relative(volume))
                                                            .rounded_full()
                                                            .bg(if volume <= 0. {
                                                                rgba(0xffffff33)
                                                            } else {
                                                                accent
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .absolute()
                                                    .inset_0()
                                                    .opacity(0.)
                                                    .cursor_pointer()
                                                    .child(Slider::new(&radio.volume_slider)),
                                            ),
                                    ),
                            ),
                    ),
            )
            .into_any_element()
    }
}

#[cfg(target_os = "linux")]
pub fn trim_memory() {}

/// Returns unused pages to the system; they fault back in on demand.
#[cfg(windows)]
pub fn trim_memory() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, SetProcessWorkingSetSize};
    unsafe {
        SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX);
    }
}

/// Linux tray over the StatusNotifierItem D-Bus protocol.
#[cfg(target_os = "linux")]
mod linux {
    use super::{Event, MediaControlEvent, PlaybackStatus};
    use ksni::{
        menu::{StandardItem, SubMenu},
        MenuItem, Tray, TrayMethods,
    };

    #[derive(Clone, Default)]
    pub struct Labels {
        info: String,
        state: String,
        toggle: String,
        next: String,
        prev: String,
        volume: String,
        mute: String,
        mini: String,
        show: String,
        quit: String,
    }

    pub fn labels(
        text: impl Fn(&str, &'static str) -> String,
        status: PlaybackStatus,
        station: Option<&str>,
        track: Option<&str>,
    ) -> Labels {
        let playing = matches!(
            status,
            PlaybackStatus::Playing | PlaybackStatus::Connecting | PlaybackStatus::Reconnecting
        );
        let info = match (
            station.filter(|name| !name.trim().is_empty()),
            track.filter(|track| !track.trim().is_empty()),
        ) {
            (Some(name), Some(track)) => {
                let line = format!("{name} - {track}");
                if line.chars().count() > 36 {
                    line.chars().take(33).collect::<String>() + "..."
                } else {
                    line
                }
            }
            (Some(name), None) => name.to_owned(),
            _ => "Radiocove".to_owned(),
        };
        Labels {
            info,
            state: match status {
                _ if playing => text("playing", "Currently Playing"),
                PlaybackStatus::Paused => text("paused", "Paused"),
                _ => text("stopped", "Stopped"),
            },
            toggle: if playing { text("pause", "Pause") } else { text("play", "Play") },
            next: text("next", "Next Station"),
            prev: text("prev", "Prev Station"),
            volume: text("volume", "Volume"),
            mute: text("mute", "Mute (0%)"),
            mini: text("miniPlayer", "Show Mini Player"),
            show: text("mainWindow", "Show Main Window"),
            quit: text("quit", "Quit"),
        }
    }

    /// The window may hide only once the tray icon exists to bring it back.
    static READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub fn ready() -> bool {
        READY.load(std::sync::atomic::Ordering::Relaxed)
    }

    struct LinuxTray {
        events: async_channel::Sender<Event>,
        labels: Labels,
        icon: Vec<ksni::Icon>,
    }

    fn action(label: &str, make: fn() -> Event) -> MenuItem<LinuxTray> {
        StandardItem {
            label: label.to_owned(),
            activate: Box::new(move |tray: &mut LinuxTray| {
                let _ = tray.events.try_send(make());
            }),
            ..Default::default()
        }
        .into()
    }

    fn info(label: &str) -> MenuItem<LinuxTray> {
        StandardItem {
            label: label.to_owned(),
            enabled: false,
            ..Default::default()
        }
        .into()
    }

    impl Tray for LinuxTray {
        fn id(&self) -> String {
            "radiocove".into()
        }

        fn title(&self) -> String {
            "Radiocove".into()
        }

        fn icon_pixmap(&self) -> Vec<ksni::Icon> {
            self.icon.clone()
        }

        fn watcher_online(&self) {
            READY.store(true, std::sync::atomic::Ordering::Relaxed);
        }

        fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
            // Without a tray host a hidden window could not be brought back.
            READY.store(false, std::sync::atomic::Ordering::Relaxed);
            true
        }

        fn activate(&mut self, x: i32, y: i32) {
            // Some hosts (Wayland) give no position: then the corner is used.
            let anchor = (x != 0 || y != 0).then_some((x as f32, y as f32, 0., 0.));
            let _ = self.events.try_send(Event::Tray(anchor));
        }

        fn menu(&self) -> Vec<MenuItem<Self>> {
            let l = &self.labels;
            vec![
                info(&l.info),
                info(&l.state),
                MenuItem::Separator,
                action(&l.toggle, || Event::Media(MediaControlEvent::Toggle)),
                action(&l.next, || Event::Media(MediaControlEvent::Next)),
                action(&l.prev, || Event::Media(MediaControlEvent::Previous)),
                SubMenu {
                    label: l.volume.clone(),
                    submenu: vec![
                        action(&l.mute, || Event::Volume(0.)),
                        action("20%", || Event::Volume(0.2)),
                        action("50%", || Event::Volume(0.5)),
                        action("80%", || Event::Volume(0.8)),
                        action("100%", || Event::Volume(1.)),
                    ],
                    ..Default::default()
                }
                .into(),
                MenuItem::Separator,
                action(&l.mini, || Event::Tray(None)),
                action(&l.show, || Event::Show),
                action(&l.quit, || Event::Quit),
            ]
        }
    }

    /// `None` when there is no runtime or D-Bus tray host.
    pub fn start(
        events: async_channel::Sender<Event>,
    ) -> Option<tokio::sync::mpsc::UnboundedSender<Labels>> {
        let runtime = crate::thumbs::runtime()?;
        let image = image::load_from_memory(include_bytes!("../assets/app/32x32.png"))
            .ok()?
            .into_rgba8();
        let (width, height) = image.dimensions();
        // StatusNotifierItem wants ARGB32 in network byte order.
        let data = image
            .pixels()
            .flat_map(|pixel| [pixel[3], pixel[0], pixel[1], pixel[2]])
            .collect();
        let icon = vec![ksni::Icon {
            width: width as i32,
            height: height as i32,
            data,
        }];
        let (updates, mut changes) = tokio::sync::mpsc::unbounded_channel::<Labels>();
        runtime.spawn(async move {
            let tray = LinuxTray {
                events,
                labels: labels(|_, fallback| fallback.to_owned(), PlaybackStatus::Stopped, None, None),
                icon,
            };
            let Ok(handle) = tray.spawn().await else {
                return;
            };
            READY.store(true, std::sync::atomic::Ordering::Relaxed);
            while let Some(labels) = changes.recv().await {
                handle.update(|tray| tray.labels = labels).await;
            }
        });
        Some(updates)
    }
}
