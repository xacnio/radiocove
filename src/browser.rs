use gpui::{prelude::*, *};
#[allow(unused_imports)]
use raw_window_handle::HasWindowHandle as _;

#[cfg(any(windows, target_os = "macos"))]
pub use native::Browser as Panel;

#[cfg(not(any(windows, target_os = "macos")))]
pub struct Panel;
#[cfg(not(any(windows, target_os = "macos")))]
impl Render for Panel {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

pub fn dock(
    url: Option<&str>,
    owner: WeakEntity<crate::Radio>,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<Panel>> {
    #[cfg(any(windows, target_os = "macos"))]
    return Some(cx.new(|cx| {
        Panel::new(
            url.filter(|url| valid_url(url)).map(str::to_owned),
            owner,
            window,
            cx,
        )
    }));

    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = window;
        open(url, owner, cx);
        None
    }
}

pub fn open(url: Option<&str>, owner: WeakEntity<crate::Radio>, cx: &mut App) {
    #[cfg(any(windows, target_os = "macos"))]
    native::open(url, owner, cx);

    #[cfg(not(any(windows, target_os = "macos")))]
    let _ = &owner;
    #[cfg(not(any(windows, target_os = "macos")))]
    if let Some(url) = url.filter(|url| valid_url(url)) {
        cx.open_url(url);
    }
}

fn valid_url(input: &str) -> bool {
    url::Url::parse(input)
        .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) mod native {
    use gpui_component::{
        input::{Input, InputEvent, InputState},
        wry, Root,
    };

    use super::*;
    use crate::shared;

    pub(crate) mod surface {
        include!("browser_surface.rs");
    }

    fn client() -> Option<reqwest::Client> {
        reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(6))
            .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/121.0.0.0 Safari/537.36")
            .build()
            .ok()
    }

    enum Kind {
        Audio,
        Html(String),
        Other,
    }

    /// Classifies the address: audio stream, or an HTML page to search.
    async fn classify(client: &reqwest::Client, url: &str, want_page: bool) -> Kind {
        let Ok(response) = client.get(url).header("Icy-MetaData", "1").send().await else {
            return Kind::Other;
        };
        let headers = response.headers();
        let kind = headers
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_lowercase();
        let audio = kind.starts_with("audio/")
            || kind.contains("mpegurl")
            || kind.contains("x-scpls")
            || kind.contains("application/ogg");
        let icy = ["icy-name", "icy-metaint", "icy-br", "x-audiocast-name"]
            .iter()
            .any(|name| headers.contains_key(*name));
        let garbage = ["image/", "video/", "font/"].iter().any(|prefix| kind.starts_with(prefix))
            || ["javascript", "json", "xml", "pdf"].iter().any(|part| kind.contains(part));
        if garbage {
            return Kind::Other;
        }
        if audio || icy {
            return Kind::Audio;
        }
        if want_page && kind.contains("text/html") {
            if response.content_length().is_some_and(|length| length > 512 * 1024) {
                return Kind::Other;
            }
            if let Ok(text) = response.text().await {
                return Kind::Html(text.chars().take(512 * 1024).collect());
            }
        }
        Kind::Other
    }

    fn looks_like_stream(address: &str) -> bool {
        let lower = address.to_lowercase();
        let Ok(parsed) = url::Url::parse(&lower) else {
            return false;
        };
        if !matches!(parsed.scheme(), "http" | "https") || lower.len() > 600 {
            return false;
        }
        let path = parsed.path();
        const STATIC: [&str; 16] = [
            ".js", ".css", ".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".ico", ".woff",
            ".woff2", ".ttf", ".json", ".xml", ".map", ".html",
        ];
        if STATIC.iter().any(|ext| path.ends_with(ext)) {
            return false;
        }
        const AUDIO: [&str; 9] = [
            ".mp3", ".aac", ".m3u8", ".m3u", ".pls", ".ogg", ".opus", ".flac", ".m4a",
        ];
        AUDIO.iter().any(|ext| lower.contains(ext))
            || ["stream", "listen", "icecast", "shoutcast"].iter().any(|word| path.contains(word))
    }

    fn addresses_in(page: &str, base: &str) -> Vec<String> {
        let page = page.replace(r"\/", "/");
        let base = url::Url::parse(base).ok();
        let mut found: Vec<String> = Vec::new();
        for (index, _) in page.match_indices("http") {
            let rest = &page[index..];
            let end = rest
                .find(|c: char| {
                    c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '\\' | ')')
                })
                .unwrap_or(rest.len());
            let candidate = &rest[..end];
            let resolved = match &base {
                Some(base) => base.join(candidate).map(|url| url.to_string()).ok(),
                None => Some(candidate.to_owned()),
            };
            if let Some(address) = resolved.filter(|address| looks_like_stream(address)) {
                if !found.contains(&address) {
                    found.push(address);
                }
            }
            if found.len() >= 6 {
                break;
            }
        }
        found
    }

    /// The address itself if it serves audio, else the streams its page links to.
    async fn find_streams(url: &str) -> Vec<String> {
        let Some(client) = client() else {
            return Vec::new();
        };
        match classify(&client, url, true).await {
            Kind::Audio => vec![url.to_owned()],
            Kind::Html(page) => {
                let mut streams = Vec::new();
                for address in addresses_in(&page, url) {
                    if matches!(classify(&client, &address, false).await, Kind::Audio) {
                        streams.push(address);
                    }
                }
                streams
            }
            Kind::Other => Vec::new(),
        }
    }

    pub fn open(url: Option<&str>, owner: WeakEntity<crate::Radio>, cx: &mut App) {
        let url = url.filter(|url| valid_url(url)).map(str::to_owned);
        let bounds = Bounds::centered(None, size(px(920.), px(640.)), cx);
        let result = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(500.), px(350.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Radiocove Browser".into()),
                    appears_transparent: false,
                    traffic_light_position: None,
                }),
                ..Default::default()
            },
            |window, cx| {
                let browser = cx.new(|cx| Browser::new(url, owner, window, cx));
                cx.new(|cx| Root::new(browser, window, cx))
            },
        );
        if let Err(error) = result {
            eprintln!("Unable to open the Radiocove browser: {error}");
        }
    }

    struct Host(raw_window_handle::RawWindowHandle);

    impl raw_window_handle::HasWindowHandle for Host {
        fn window_handle(
            &self,
        ) -> Result<raw_window_handle::WindowHandle<'_>, raw_window_handle::HandleError> {
            // The handle belongs to the app window, which outlives the browser.
            Ok(unsafe { raw_window_handle::WindowHandle::borrow_raw(self.0) })
        }
    }

    enum BrowserEvent {
        Navigated(String),
        /// Reported by the page; still has to be checked over HTTP.
        Candidate(Stream),
        /// Confirmed to be an audio stream.
        Stream(Stream),
    }

    #[derive(Clone, serde::Deserialize)]
    struct Stream {
        url: String,
        title: String,
        #[serde(default)]
        favicon: String,
    }

    pub struct Browser {
        address: Entity<InputState>,
        web: Option<Entity<surface::Surface>>,
        navigation: async_channel::Receiver<BrowserEvent>,
        events: async_channel::Sender<BrowserEvent>,
        runtime: Option<tokio::runtime::Handle>,
        probed: std::collections::HashSet<String>,
        streams: Vec<Stream>,
        saved: Vec<String>,
        owner: WeakEntity<crate::Radio>,
        current: Option<String>,
        error: Option<String>,
        labels: serde_json::Value,
        _input: Subscription,
    }

    impl Browser {
        pub fn new(
            url: Option<String>,
            owner: WeakEntity<crate::Radio>,
            window: &mut Window,
            cx: &mut Context<Self>,
        ) -> Self {
            let url = url.or_else(|| Some("https://www.google.com".to_owned()));
            let data_dir = shared::data_directory().unwrap_or_else(|| ".".into());
            let prefs = crate::backend::settings::Settings::load(&data_dir);
            let labels = shared::translations(prefs.language.as_deref());
            let address = cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("https://")
                    .default_value(url.clone().unwrap_or_default())
            });
            let (tx, navigation) = async_channel::bounded(16);
            let stream_sender = tx.clone();
            let events = tx.clone();
            let runtime = crate::thumbs::runtime();
            let start_url = url.clone();
            let handle = window.window_handle().map(|handle| handle.as_raw()).ok();
            let mut error = None;
            // WebView2 re-enters GPUI while initialising, so build it with no app borrow held.
            cx.spawn_in(window, async move |this, cx| {
                let Some(handle) = handle else {
                    return;
                };
                let mut builder = wry::WebViewBuilder::new()
                    // Players usually live in an iframe, so run in every frame.
                    .with_initialization_script_for_main_only(
                        include_str!("browser-streams.js"),
                        false,
                    )
                    .with_ipc_handler(move |message| {
                        if message.body().len() > 8192 {
                            return;
                        }
                        if let Ok(stream) = serde_json::from_str::<Stream>(message.body()) {
                            if valid_url(&stream.url) {
                                let _ = stream_sender.try_send(BrowserEvent::Candidate(stream));
                            }
                        }
                    })
                    .with_navigation_handler(move |url| {
                        if url == "about:blank" || valid_url(&url) {
                            let _ = tx.try_send(BrowserEvent::Navigated(url));
                            true
                        } else {
                            false
                        }
                    })
                    .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny);
                if let Some(url) = &start_url {
                    builder = builder.with_url(url);
                }
                let popup = surface::Popup::create(handle);
                let result = builder.build_as_child(&Host(popup.raw_handle()));
                let _ = this.update_in(cx, |this, window, cx| match result {
                    Ok(webview) => {
                        let _ = window;
                        this.web = Some(cx.new(|_| surface::Surface::new(webview, popup, handle)));
                        this.keep_placed(cx);
                        cx.notify();
                    }
                    Err(failure) => {
                        this.error = Some(failure.to_string());
                        cx.notify();
                    }
                });
            })
            .detach();
            let web: Option<Entity<surface::Surface>> = None;
            let _ = &mut error;
            let input = cx.subscribe(&address, |this, _, event, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    this.navigate(cx);
                }
            });
            // Navigation events can originate from the platform WebView thread.
            cx.on_next_frame(window, |this, window, cx| this.track_navigation(window, cx));
            Self {
                address,
                web,
                current: url,
                navigation,
                events,
                runtime,
                probed: std::collections::HashSet::new(),
                streams: Vec::new(),
                saved: Vec::new(),
                owner,
                error,
                labels,
                _input: input,
            }
        }

        fn track_navigation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
            let navigation = self.navigation.clone();
            cx.spawn_in(window, async move |this, cx| {
                while let Ok(event) = navigation.recv().await {
                    if this
                        .update_in(cx, |this, window, cx| {
                            match event {
                                BrowserEvent::Navigated(url) => {
                                    if valid_url(&url) {
                                        if this.current.as_deref() != Some(&url) {
                                            this.streams.clear();
                                            this.probed.clear();
                                        }
                                        this.current = Some(url.clone());
                                        this.address.update(cx, |input, cx| {
                                            input.set_value(url, window, cx)
                                        });
                                    }
                                }
                                BrowserEvent::Candidate(stream) => {
                                    if cfg!(debug_assertions) {
                                        eprintln!("stream candidate: {}", stream.url);
                                    }
                                    if let Some(runtime) = &this.runtime {
                                        if this.probed.len() < 150 && this.probed.insert(stream.url.clone()) {
                                            let events = this.events.clone();
                                            runtime.spawn(async move {
                                                let found = find_streams(&stream.url).await;
                                                if cfg!(debug_assertions) {
                                                    eprintln!("stream probe {}: {}", found.len(), stream.url);
                                                }
                                                for url in found {
                                                    let _ = events.try_send(BrowserEvent::Stream(Stream {
                                                        url,
                                                        ..stream.clone()
                                                    }));
                                                }
                                            });
                                        }
                                    }
                                }
                                BrowserEvent::Stream(stream) => {
                                    if this.streams.len() < 12
                                        && !this.streams.iter().any(|item| item.url == stream.url)
                                    {
                                        this.streams.push(stream);
                                    }
                                }
                            }
                            cx.notify();
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            })
            .detach();
        }

        /// Moving the window does not trigger a render.
        fn keep_placed(&mut self, cx: &mut Context<Self>) {
            cx.spawn(async move |this, cx| loop {
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(33))
                    .await;
                let alive = this
                    .update(cx, |this, cx| {
                        if let Some(web) = &this.web {
                            web.update(cx, |web, _| web.place());
                        }
                    })
                    .is_ok();
                if !alive {
                    break;
                }
            })
            .detach();
        }

        fn save_stream(&mut self, stream: Stream, cx: &mut Context<Self>) {
            let url = stream.url.clone();
            let Ok(result) = self.owner.update(cx, |radio, cx| {
                radio
                    .store
                    .update(|stations| {
                        if !stations.iter().any(|item| item.url_resolved == url) {
                            let title: String = stream.title.trim().chars().take(128).collect();
                            let name = if title.is_empty() {
                                url::Url::parse(&url)
                                    .ok()
                                    .and_then(|url| url.host_str().map(str::to_owned))
                                    .unwrap_or_else(|| url.clone())
                            } else {
                                title
                            };
                            crate::backend::library::push(
                                stations,
                                crate::backend::stations::Station {
                                    stationuuid: uuid::Uuid::new_v4().to_string(),
                                    name,
                                    url_resolved: url.clone(),
                                    favicon: if valid_url(&stream.favicon) {
                                        stream.favicon.clone()
                                    } else {
                                        String::new()
                                    },
                                    ..Default::default()
                                },
                            );
                        }
                    })
                    .map(|stations| {
                        radio.set_library(stations);
                        cx.notify();
                    })
            }) else {
                return;
            };
            match result {
                Ok(()) => self.saved.push(url),
                Err(error) => self.error = Some(error.to_string()),
            }
            cx.notify();
        }

        pub fn set_visible(&self, visible: bool, cx: &mut App) {
            if let Some(web) = &self.web {
                if web.read(cx).visible() != visible {
                    web.update(cx, |web, _| {
                        if visible {
                            web.show();
                        } else {
                            web.hide();
                        }
                    });
                }
            }
        }

        pub fn current_url(&self) -> Option<String> {
            self.current.clone()
        }

        fn navigate(&mut self, cx: &mut Context<Self>) {
            let value = self.address.read(cx).value();
            let address = value.trim();
            let url = if address.contains("://") {
                address.to_owned()
            } else {
                format!("https://{address}")
            };
            if !valid_url(&url) {
                self.error = Some(
                    self.label("invalidUrl", "Enter a valid HTTP or HTTPS address.")
                        .to_string(),
                );
            } else if let Some(web) = &self.web {
                self.error = web
                    .read(cx)
                    .raw()
                    .load_url(&url)
                    .err()
                    .map(|error| error.to_string());
                if self.error.is_none() {
                    self.current = Some(url);
                }
            } else {
                cx.open_url(&url);
            }
            cx.notify();
        }

        fn label(&self, key: &str, fallback: &'static str) -> SharedString {
            self.labels["browser"][key]
                .as_str()
                .unwrap_or(fallback)
                .to_owned()
                .into()
        }
    }

    impl Render for Browser {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            use gpui_component::ActiveTheme;
            let theme = cx.theme();
            let button = |id, caption: SharedString| {
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .h(px(34.))
                    .px_3()
                    .rounded_md()
                    .bg(theme.colors.muted)
                    .cursor_pointer()
                    .child(caption)
            };
            let foreground = theme.colors.foreground;
            let glyph = move |id, name: &'static str| {
                div()
                    .id(id)
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(34.))
                    .rounded_md()
                    .bg(theme.colors.muted)
                    .cursor_pointer()
                    .child(
                        svg()
                            .path(format!("icons/{name}.svg"))
                            .size(px(16.))
                            .flex_shrink_0()
                            .text_color(foreground),
                    )
            };
            div()
                .size_full()
                .flex()
                .flex_col()
                .font_family("Manrope")
                .bg(theme.colors.background)
                .text_color(theme.colors.foreground)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .p_2()
                        .child(glyph("back", "arrow-left").on_click(cx.listener(
                            |this, _, _, cx| {
                                if let Some(web) = &this.web {
                                    let _ = web.update(cx, |web, _| web.back());
                                }
                            },
                        )))
                        .child(glyph("forward", "arrow-right").on_click(cx.listener(
                            |this, _, _, cx| {
                                if let Some(web) = &this.web {
                                    let _ = web.read(cx).raw().evaluate_script("history.forward()");
                                }
                            },
                        )))
                        .child(glyph("reload", "rotate-cw").on_click(cx.listener(
                            |this, _, _, cx| {
                                if let Some(web) = &this.web {
                                    let _ = web.read(cx).raw().reload();
                                }
                            },
                        )))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&self.address).h(px(34.))),
                        )
                        .child(
                            button("go", self.label("go", "Go"))
                                .on_click(cx.listener(|this, _, _, cx| this.navigate(cx))),
                        )
                        .children(self.current.clone().map(|url| {
                            glyph("external", "external-link")
                                .on_click(move |_, _, cx| cx.open_url(&url))
                        })),
                )
                .children(self.error.as_ref().map(|error| {
                    div()
                        .px_3()
                        .pb_2()
                        .text_xs()
                        .text_color(theme.colors.danger)
                        .child(error.clone())
                }))
                .children((!self.streams.is_empty()).then(|| {
                    div()
                        .id("detected-streams")
                        .max_h(px(120.))
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .px_2()
                        .pb_2()
                        .children(self.streams.iter().enumerate().map(|(index, stream)| {
                            let stream = stream.clone();
                            let saved = self.saved.contains(&stream.url);
                            div()
                                .id(index)
                                .flex()
                                .items_center()
                                .gap_2()
                                .min_w_0()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .child(stream.url.clone()),
                                )
                                .children((!saved).then(|| {
                                    button("save-stream", self.label("addRadio", "Add Radio"))
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.save_stream(stream.clone(), cx)
                                        }))
                                }))
                                .children(saved.then(|| div().text_xs().child("\u{2713}")))
                        }))
                }))
                .child(div().flex_1().min_h_0().children(self.web.clone()))
        }
    }
}
