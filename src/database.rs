//! The radio-browser.info search dialog with bulk adding.

use std::{
    collections::{BTreeMap, HashSet},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use gpui_component::{
    input::{Input, InputEvent, InputState},
    scroll::{Scrollbar, ScrollbarShow},
    select::{SearchableVec, Select, SelectEvent, SelectState},
    IndexPath, Sizable,
};
use crate::backend::{
    library,
    stations::{self, Station},
};

use crate::{
    playback::Command,
    thumbs,
    toast::Toast,
    visuals::{alpha, icon},
    Radio,
};

const PAGE: usize = 100;
const ROW: f32 = 76.;

const COUNTRY: usize = 0;
const STATE: usize = 1;
const LANGUAGE: usize = 2;
const TAG: usize = 3;

type Choice = Entity<SelectState<SearchableVec<SharedString>>>;

pub struct Database {
    query: Entity<InputState>,
    /// Country, state, language, tag. The first item of each means "any".
    filters: [Choice; 4],
    hide_broken: bool,
    only_verified: bool,
    results: Vec<Station>,
    checked: HashSet<String>,
    /// Identifies the newest search; older answers are dropped.
    request: u64,
    searching: bool,
    has_next: bool,
    /// Stations processed and total while adding.
    adding: Option<(usize, usize)>,
    abort_add: Arc<AtomicBool>,
    preview: Option<String>,
    scroll: UniformListScrollHandle,
    debounce: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

fn text(radio: &Radio, key: &str, fallback: &'static str) -> SharedString {
    radio.label("apiSearch", key, fallback)
}

fn filter_label(radio: &Radio, index: usize) -> SharedString {
    let (key, fallback) = [
        ("country", "Country"),
        ("state", "State"),
        ("language", "Language"),
        ("tag", "Tag"),
    ][index];
    text(radio, key, fallback)
}

fn with_any(any: SharedString, names: Vec<String>) -> SearchableVec<SharedString> {
    let mut items = vec![any];
    items.extend(names.into_iter().map(SharedString::from));
    SearchableVec::new(items)
}

/// Most frequent first.
fn ranked<'a>(values: impl Iterator<Item = &'a str>, lowercase: bool) -> Vec<String> {
    let mut counts = BTreeMap::<String, usize>::new();
    for value in values.map(str::trim).filter(|value| !value.is_empty()) {
        let value = if lowercase {
            value.to_lowercase()
        } else {
            value.to_owned()
        };
        *counts.entry(value).or_default() += 1;
    }
    let mut counts: Vec<_> = counts.into_iter().collect();
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    counts.into_iter().map(|(name, _)| name).collect()
}

impl Radio {
    pub fn open_database(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let placeholder = text(self, "searchPlaceholder", "Type radio name...");
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let filters = [COUNTRY, STATE, LANGUAGE, TAG].map(|index| {
            let any = filter_label(self, index);
            cx.new(|cx| {
                SelectState::new(
                    with_any(any, Vec::new()),
                    Some(IndexPath::default()),
                    window,
                    cx,
                )
                .searchable(true)
            })
        });
        let mut subscriptions = vec![cx.subscribe_in(
            &query,
            window,
            |radio, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => radio.database_changed(window, cx),
                InputEvent::PressEnter { .. } => radio.database_search(false, window, cx),
                _ => {}
            },
        )];
        for (index, filter) in filters.iter().enumerate() {
            subscriptions.push(cx.subscribe_in(
                filter,
                window,
                move |radio, _, _: &SelectEvent<SearchableVec<SharedString>>, window, cx| {
                    if index == COUNTRY {
                        radio.database_load_states(window, cx);
                    }
                    radio.database_changed(window, cx);
                },
            ));
        }
        self.database = Some(Database {
            query,
            filters,
            hide_broken: true,
            only_verified: false,
            results: Vec::new(),
            checked: HashSet::new(),
            request: 0,
            searching: false,
            has_next: false,
            adding: None,
            abort_add: Arc::default(),
            preview: None,
            scroll: UniformListScrollHandle::new(),
            debounce: None,
            _subscriptions: subscriptions,
        });
        self.database_load_filters(window, cx);
        cx.notify();
    }

    pub fn close_database(&mut self, cx: &mut Context<Self>) {
        if let Some(database) = self.database.take() {
            database.abort_add.store(true, Ordering::Relaxed);
            if database.preview.is_some() {
                let _ = self.commands.send(Command::PreviewStop);
            }
        }
        cx.notify();
    }

    fn database_options(
        &mut self,
        index: usize,
        names: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let any = filter_label(self, index);
        let Some(database) = &self.database else { return };
        database.filters[index].update(cx, |state, cx| {
            state.set_items(with_any(any, names), window, cx);
            state.set_selected_index(Some(IndexPath::default()), window, cx);
        });
    }

    fn database_choice(&self, index: usize, cx: &App) -> Option<String> {
        let value = self.database.as_ref()?.filters[index]
            .read(cx)
            .selected_value()?
            .clone();
        (value != filter_label(self, index)).then(|| value.to_string())
    }

    fn database_load_filters(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let request = self.runtime.spawn(async {
            tokio::join!(
                stations::countries(),
                stations::languages(),
                stations::tags(Some(200))
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok((countries, languages, tags)) = request.await else {
                return;
            };
            let _ = this.update_in(cx, |radio, window, cx| {
                if let Ok(mut countries) = countries {
                    countries.sort_by_key(|country| country.name.to_lowercase());
                    let names = countries.into_iter().map(|item| item.name).collect();
                    radio.database_options(COUNTRY, names, window, cx);
                }
                if let Ok(mut languages) = languages {
                    languages.sort_by(|a, b| b.stationcount.cmp(&a.stationcount));
                    let names = languages
                        .into_iter()
                        .filter(|item| !item.name.is_empty() && item.stationcount > 5)
                        .map(|item| item.name)
                        .collect();
                    radio.database_options(LANGUAGE, names, window, cx);
                }
                if let Ok(mut tags) = tags {
                    tags.sort_by(|a, b| b.stationcount.cmp(&a.stationcount));
                    let names = tags
                        .into_iter()
                        .filter(|item| !item.name.is_empty() && item.stationcount > 10)
                        .map(|item| item.name)
                        .collect();
                    radio.database_options(TAG, names, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn database_load_states(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.database_options(STATE, Vec::new(), window, cx);
        let Some(country) = self.database_choice(COUNTRY, cx) else {
            return;
        };
        let wanted = country.clone();
        let request = self.runtime.spawn(stations::states(country));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(mut states)) = request.await else {
                return;
            };
            let _ = this.update_in(cx, |radio, window, cx| {
                if radio.database_choice(COUNTRY, cx).as_deref() != Some(&wanted) {
                    return;
                }
                states.sort_by_key(|state| state.name.to_lowercase());
                let names = states.into_iter().map(|item| item.name).collect();
                radio.database_options(STATE, names, window, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// A new query or filter: forget the results and search again shortly.
    fn database_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let task = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(500))
                .await;
            let _ = this.update_in(cx, |radio, window, cx| {
                radio.database_search(false, window, cx)
            });
        });
        if let Some(database) = &mut self.database {
            database.request += 1;
            database.results.clear();
            database.checked.clear();
            database.searching = false;
            database.has_next = false;
            database.debounce = Some(task);
        }
        cx.notify();
    }

    /// `more` fetches the next page; `all` keeps paging to the end.
    fn database_fetch(
        &mut self,
        more: bool,
        all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let value = |index| self.database_choice(index, cx);
        let (country, state, language, tag) =
            (value(COUNTRY), value(STATE), value(LANGUAGE), value(TAG));
        let Some(database) = &mut self.database else { return };
        if more && (database.searching || !database.has_next) {
            return;
        }
        database.debounce = None;
        database.request += 1;
        database.searching = true;
        if !more {
            database.results.clear();
            database.checked.clear();
            database.has_next = false;
        }
        let request = database.request;
        let name = database.query.read(cx).value().trim().to_owned();
        let name = (!name.is_empty()).then_some(name);
        let (hide_broken, only_verified) = (database.hide_broken, database.only_verified);
        let mut offset = database.results.len();
        let runtime = self.runtime.clone();
        cx.spawn_in(window, async move |this, cx| loop {
            let page = runtime
                .spawn(stations::search(
                    name.clone(),
                    country.clone(),
                    state.clone(),
                    language.clone(),
                    tag.clone(),
                    Some(PAGE as u32),
                    Some(offset as u32),
                    Some(hide_broken),
                    Some(only_verified),
                ))
                .await
                .map_err(|error| error.to_string())
                .and_then(|result| result.map_err(|error| error.to_string()));
            offset += PAGE;
            let again = this.update_in(cx, |radio, window, cx| {
                radio.database_page(request, page, all, window, cx)
            });
            if !matches!(again, Ok(true)) {
                break;
            }
        })
        .detach();
        cx.notify();
    }

    fn database_search(&mut self, more: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.database_fetch(more, false, window, cx);
    }

    /// Takes in one page; true when the next one should be fetched right away.
    fn database_page(
        &mut self,
        request: u64,
        page: Result<Vec<Station>, String>,
        all: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(database) = &mut self.database else {
            return false;
        };
        if database.request != request {
            return false;
        }
        cx.notify();
        let page = match page {
            Ok(page) => page,
            Err(error) => {
                database.searching = false;
                database.has_next = false;
                let title = text(self, "searchError", "Search error: ");
                self.toast(Toast::error(title, error.into()), cx);
                return false;
            }
        };
        let full = page.len() == PAGE;
        // Filters offer only what the results contain.
        let languages = ranked(page.iter().flat_map(|s| s.language.split(',')), true);
        let tags = ranked(page.iter().flat_map(|s| s.tags.split(',')), true);
        let states = ranked(page.iter().map(|s| s.state.as_str()), false);
        database.results.extend(page);
        database.has_next = full;
        database.searching = full && all;
        for (index, names) in [(LANGUAGE, languages), (TAG, tags), (STATE, states)] {
            if !names.is_empty() && self.database_choice(index, cx).is_none() {
                self.database_options(index, names, window, cx);
            }
        }
        full && all
    }

    /// Stops the running search, keeping what has arrived.
    fn database_stop(&mut self, cx: &mut Context<Self>) {
        if let Some(database) = &mut self.database {
            database.request += 1;
            database.searching = false;
            database.debounce = None;
        }
        cx.notify();
    }

    fn database_preview(&mut self, station: Station, cx: &mut Context<Self>) {
        let Some(database) = &mut self.database else { return };
        if database.preview.as_deref() == Some(&station.stationuuid) {
            database.preview = None;
            let _ = self.commands.send(Command::PreviewStop);
            cx.notify();
            return;
        }
        if station.url_resolved.is_empty() {
            return;
        }
        database.preview = Some(station.stationuuid.clone());
        // The preview replaces what is playing.
        self.stop(cx);
        let (reply, result) = async_channel::bounded(1);
        let volume = self.volume * 0.6;
        let _ = self.commands.send(Command::Preview {
            url: station.url_resolved,
            volume,
            device: self.settings.output_device.clone(),
            skip_ads: self.settings.skip_ads,
            reply,
        });
        let id = station.stationuuid;
        cx.spawn(async move |this, cx| {
            let Ok(Err(error)) = result.recv().await else {
                return;
            };
            let _ = this.update(cx, |radio, cx| {
                if let Some(database) = &mut radio.database {
                    if database.preview.as_deref() == Some(&id) {
                        database.preview = None;
                    }
                }
                let title = radio.label("notifications", "error", "Error");
                radio.toast(Toast::error(title, error.into()), cx);
            });
        })
        .detach();
        cx.notify();
    }

    fn database_add(&mut self, cx: &mut Context<Self>) {
        let Some(database) = &mut self.database else { return };
        if database.adding.is_some() {
            return;
        }
        let chosen: Vec<Station> = database
            .results
            .iter()
            .filter(|station| database.checked.contains(&station.stationuuid))
            .cloned()
            .collect();
        if chosen.is_empty() {
            return;
        }
        let total = chosen.len();
        database.adding = Some((0, total));
        database.abort_add = Arc::default();
        let abort = database.abort_add.clone();
        let done = Arc::new(AtomicUsize::new(0));
        let request = self.runtime.spawn(cache_logos(chosen, done.clone(), abort.clone()));
        cx.spawn(async move |this, cx| {
            while !request.is_finished() && !abort.load(Ordering::Relaxed) {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let alive = this.update(cx, |radio, cx| {
                    if let Some(database) = &mut radio.database {
                        database.adding = Some((done.load(Ordering::Relaxed), total));
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    return;
                }
            }
            if abort.load(Ordering::Relaxed) {
                request.abort();
                let _ = this.update(cx, |radio, cx| {
                    if let Some(database) = &mut radio.database {
                        database.adding = None;
                        cx.notify();
                    }
                });
                return;
            }
            let Ok(chosen) = request.await else { return };
            let _ = this.update(cx, |radio, cx| radio.database_save(chosen, cx));
        })
        .detach();
        cx.notify();
    }

    fn database_save(&mut self, chosen: Vec<Station>, cx: &mut Context<Self>) {
        let count = chosen.len();
        let saved = self.store.update(|stations| {
            for station in chosen {
                library::push(
                    stations,
                    Station {
                        stationuuid: uuid::Uuid::new_v4().to_string(),
                        is_favorite: false,
                        ..station
                    },
                );
            }
        });
        match saved {
            Ok(stations) => {
                self.set_library(stations);
                let message = text(self, "addedSuccess", "{{count}} radios added!")
                    .replace("{{count}}", &count.to_string());
                let title = self.label("notifications", "success", "Success");
                self.toast(Toast::success(title, message.into()), cx);
                self.close_database(cx);
            }
            Err(error) => {
                if let Some(database) = &mut self.database {
                    database.adding = None;
                }
                let title = text(self, "addedFail", "Radios could not be added.");
                self.toast(Toast::error(title, error.to_string().into()), cx);
            }
        }
        cx.notify();
    }
}

/// Logos become local files, 15 downloads at a time.
async fn cache_logos(
    mut stations: Vec<Station>,
    done: Arc<AtomicUsize>,
    abort: Arc<AtomicBool>,
) -> Vec<Station> {
    let Some(cache) = crate::shared::cache_directory() else {
        return stations;
    };
    let _ = std::fs::create_dir_all(&cache);
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap_or_default();
    let permits = Arc::new(tokio::sync::Semaphore::new(15));
    let mut tasks = tokio::task::JoinSet::new();
    for (index, station) in stations.iter().enumerate() {
        let url = station.favicon.clone();
        let (client, cache) = (client.clone(), cache.clone());
        let (permits, done, abort) = (permits.clone(), done.clone(), abort.clone());
        tasks.spawn(async move {
            let _permit = permits.acquire_owned().await;
            let local = if url.starts_with("http") && !abort.load(Ordering::Relaxed) {
                cache_logo(&client, &url, &cache).await
            } else {
                None
            };
            done.fetch_add(1, Ordering::Relaxed);
            (index, local)
        });
    }
    while let Some(result) = tasks.join_next().await {
        if let Ok((index, Some(local))) = result {
            stations[index].favicon = local;
        }
    }
    stations
}

async fn cache_logo(
    client: &reqwest::Client,
    url: &str,
    cache: &std::path::Path,
) -> Option<String> {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut hasher);
    let path = cache.join(format!("cover_{}.png", hasher.finish()));
    if !std::fs::read(&path).is_ok_and(|bytes| bytes.starts_with(b"\x89PNG")) {
        let response = client.get(url).send().await.ok()?;
        if !response.status().is_success() || response.content_length() > Some(5_000_000) {
            return None;
        }
        let bytes = response.bytes().await.ok()?;
        crate::artwork::decode(&bytes)?
            .thumbnail(64, 64)
            .save_with_format(&path, image::ImageFormat::Png)
            .ok()?;
    }
    let value = path.to_string_lossy().replace('\\', "/");
    Some(if cfg!(windows) {
        format!("file:///{value}")
    } else {
        format!("file://{value}")
    })
}

fn checkbox(radio: &Radio, checked: bool, size: f32) -> Div {
    let p = &radio.palette;
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(4.))
        .border_1()
        .border_color(if checked { p.accent } else { alpha(p.subtle, 0.6) })
        .flex()
        .items_center()
        .justify_center()
        .when(checked, |mark| {
            mark.bg(p.accent)
                .child(icon("check", size - 5., p.primary))
        })
}

fn spinner(color: Rgba, size: f32) -> impl IntoElement {
    svg()
        .path("icons/refresh-cw.svg")
        .size(px(size))
        .flex_shrink_0()
        .text_color(color)
        .with_animation(
            "database-spin",
            Animation::new(Duration::from_secs(1)).repeat(),
            |svg, progress| svg.with_transformation(Transformation::rotate(percentage(progress))),
        )
}

fn row(radio: &Radio, index: usize, cx: &Context<Radio>) -> Option<Div> {
    let p = &radio.palette;
    let database = radio.database.as_ref()?;
    let station = database.results.get(index)?.clone();
    let checked = database.checked.contains(&station.stationuuid);
    let playing = database.preview.as_deref() == Some(&station.stationuuid);

    let logo = match thumbs::get(&station.favicon, 48. * crate::ui::scale()) {
        thumbs::Thumb::Ready(source) => img(source)
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        _ => div()
            .text_size(px(20.))
            .font_weight(FontWeight::BOLD)
            .text_color(alpha(p.accent, 0.5))
            .child(
                station
                    .name
                    .trim()
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_uppercase()
                    .to_string(),
            )
            .into_any_element(),
    };
    let mut place = station.country.clone();
    for part in [&station.state, &station.tags] {
        if !part.is_empty() {
            place.push_str(" \u{2022} ");
            place.push_str(part);
        }
    }
    let mut stream = Vec::new();
    if station.bitrate > 0 {
        stream.push(format!("{} kbps", station.bitrate));
    }
    if station.clickcount > 0 {
        stream.push(format!("{} \u{25b6}", station.clickcount));
    }

    let toggle = station.stationuuid.clone();
    let preview = station.clone();
    Some(
        div().h(px(ROW)).w_full().pb(px(4.)).pr(px(10.)).child(
            div()
                .id(("database-row", index))
                .size_full()
                .flex()
                .items_center()
                .gap(px(12.))
                .px(px(12.))
                .rounded_lg()
                .border_1()
                .border_color(rgba(0x00000000))
                .cursor_pointer()
                .hover(|style| style.bg(p.hover).border_color(alpha(p.border, 0.4)))
                .when(checked, |row| {
                    row.bg(alpha(p.accent, 0.1))
                        .border_color(alpha(p.accent, 0.3))
                })
                .on_click(cx.listener(move |radio, _, _, cx| {
                    if let Some(database) = &mut radio.database {
                        if database.adding.is_none() && !database.checked.remove(&toggle) {
                            database.checked.insert(toggle.clone());
                        }
                        cx.notify();
                    }
                }))
                .child(checkbox(radio, checked, 16.))
                .child(
                    div()
                        .size(px(48.))
                        .flex_shrink_0()
                        .rounded_lg()
                        .overflow_hidden()
                        .bg(p.active)
                        .border_1()
                        .border_color(alpha(p.border, 0.5))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(logo),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .px(px(4.))
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    div()
                                        .min_w_0()
                                        .truncate()
                                        .text_size(px(13.))
                                        .line_height(px(17.))
                                        .font_weight(FontWeight::BOLD)
                                        .child(station.name.clone()),
                                )
                                .when(station.lastcheckok == 1, |line| {
                                    line.child(
                                        div()
                                            .size(px(15.))
                                            .flex_shrink_0()
                                            .rounded_full()
                                            .bg(p.accent)
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(icon("check", 10., p.primary)),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .truncate()
                                .text_size(px(11.))
                                .line_height(px(15.))
                                .text_color(p.muted)
                                .child(place),
                        )
                        .child(
                            div()
                                .mt(px(2.))
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .text_size(px(10.))
                                .line_height(px(14.))
                                .text_color(p.subtle)
                                .when(!station.codec.is_empty(), |line| {
                                    line.child(
                                        div()
                                            .px(px(6.))
                                            .rounded(px(4.))
                                            .bg(alpha(p.hover, 0.8))
                                            .text_color(p.muted)
                                            .child(station.codec.to_uppercase()),
                                    )
                                })
                                .child(stream.join("  \u{2022}  ")),
                        ),
                )
                .child(
                    div()
                        .id(("database-preview", index))
                        .size(px(32.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(if playing { p.accent } else { p.surface })
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .when(!playing, |button| {
                            button.hover(|style| style.bg(alpha(p.accent, 0.2)))
                        })
                        .child(icon(
                            if playing { "pause" } else { "play" },
                            14.,
                            if playing { p.primary } else { p.muted },
                        ))
                        .on_click(cx.listener(move |radio, _, _, cx| {
                            cx.stop_propagation();
                            radio.database_preview(preview.clone(), cx);
                        })),
                ),
        ),
    )
}

fn option(
    radio: &Radio,
    id: &'static str,
    label: SharedString,
    checked: bool,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .gap(px(8.))
        .cursor_pointer()
        .text_size(px(11.))
        .text_color(radio.palette.muted)
        .child(checkbox(radio, checked, 14.))
        .child(label)
}

fn round_button(radio: &Radio, id: &'static str, symbol: &'static str) -> Stateful<Div> {
    let p = &radio.palette;
    div()
        .id(id)
        .size(px(40.))
        .rounded_full()
        .bg(p.accent)
        .shadow_lg()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(|style| style.bg(alpha(p.accent, 0.85)))
        .occlude()
        .child(icon(symbol, 20., p.primary))
}

fn results(radio: &Radio, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    let database = radio.database.as_ref().unwrap();
    let count = database.results.len();
    let area = div()
        .relative()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .rounded_lg()
        .bg(p.surface)
        .p(px(4.))
        .overflow_hidden();

    if count == 0 {
        return area.items_center().justify_center().child(if database.searching {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(12.))
                .child(spinner(p.accent, 30.))
                .child(
                    div()
                        .text_color(p.muted)
                        .child(text(radio, "searching", "Searching...")),
                )
                .child(
                    div()
                        .id("database-stop")
                        .px(px(16.))
                        .py(px(6.))
                        .rounded_full()
                        .bg(alpha(p.danger, 0.1))
                        .text_color(p.danger)
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .cursor_pointer()
                        .child(radio.label("common", "stop", "Stop"))
                        .on_click(cx.listener(|radio, _, _, cx| radio.database_stop(cx))),
                )
        } else {
            div()
                .text_color(p.muted)
                .child(text(radio, "startSearching", "Start by searching."))
        });
    }

    let scrolled = -f32::from(database.scroll.0.borrow().base_handle.offset().y);
    let height = f32::from(database.scroll.0.borrow().base_handle.bounds().size.height);
    let end = scrolled + height < count as f32 * ROW * crate::ui::scale() - 100.;
    area.child(
        uniform_list(
            "database-results",
            count,
            cx.processor(|radio, range: std::ops::Range<usize>, window, cx| {
                let near_end = radio.database.as_ref().is_some_and(|database| {
                    database.has_next
                        && !database.searching
                        && range.end + 20 >= database.results.len()
                });
                if near_end {
                    cx.defer_in(window, |radio, window, cx| {
                        radio.database_search(true, window, cx)
                    });
                }
                range.filter_map(|index| row(radio, index, cx)).collect()
            }),
        )
        .track_scroll(database.scroll.clone())
        .flex_1()
        .min_h_0()
        .w_full(),
    )
    .child(Scrollbar::vertical(&database.scroll).scrollbar_show(ScrollbarShow::Always))
    .child(
        div()
            .absolute()
            .right(px(32.))
            .bottom(px(24.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .when(scrolled > 300., |buttons| {
                buttons.child(
                    round_button(radio, "database-top", "chevron-up").on_click(cx.listener(
                        |radio, _, _, cx| {
                            if let Some(database) = &radio.database {
                                database.scroll.scroll_to_item(0, ScrollStrategy::Top);
                                cx.notify();
                            }
                        },
                    )),
                )
            })
            .when(count > 50 && (database.has_next || end), |buttons| {
                buttons.child(
                    round_button(radio, "database-bottom", "chevron-down").on_click(cx.listener(
                        |radio, _, _, cx| {
                            if let Some(database) = &radio.database {
                                let last = database.results.len().saturating_sub(1);
                                database.scroll.scroll_to_item(last, ScrollStrategy::Bottom);
                                cx.notify();
                            }
                        },
                    )),
                )
            }),
    )
    .when(database.searching, |area| {
        area.child(
            div()
                .absolute()
                .bottom(px(16.))
                .left_0()
                .right_0()
                .flex()
                .justify_center()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .px(px(16.))
                        .py(px(8.))
                        .rounded_full()
                        .bg(p.secondary)
                        .border_1()
                        .border_color(alpha(p.border, 0.6))
                        .shadow_lg()
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .occlude()
                        .child(spinner(p.accent, 14.))
                        .child(text(radio, "loadingMore", "Loading more stations..."))
                        .child(
                            div()
                                .id("database-stop-more")
                                .size(px(20.))
                                .rounded_full()
                                .bg(alpha(p.danger, 0.2))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .child(icon("square", 10., p.danger))
                                .on_click(
                                    cx.listener(|radio, _, _, cx| radio.database_stop(cx)),
                                ),
                        ),
                ),
        )
    })
}

fn footer(radio: &Radio, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    let database = radio.database.as_ref().unwrap();
    let count = database.results.len();
    let enabled = !database.checked.is_empty() && database.adding.is_none();
    let button = match database.adding {
        Some((done, total)) => text(radio, "adding", "Adding ({{done}}/{{total}})")
            .replace("{{done}}", &done.to_string())
            .replace("{{total}}", &total.to_string())
            .into(),
        None => text(radio, "addToLibrary", "Add to Library"),
    };
    div()
        .mt(px(16.))
        .pt(px(16.))
        .border_t_1()
        .border_color(p.border)
        .flex()
        .flex_col()
        .flex_shrink_0()
        .children(database.adding.map(|(done, total)| {
            div()
                .mb(px(16.))
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .text_size(px(11.))
                        .font_weight(FontWeight::BOLD)
                        .child(
                            div()
                                .text_color(p.muted)
                                .child(text(radio, "addingRadios", "Adding radios...")),
                        )
                        .child(
                            div()
                                .flex()
                                .gap(px(10.))
                                .child(
                                    div()
                                        .text_color(p.accent)
                                        .child(format!("{done} / {total}")),
                                )
                                .child(
                                    div()
                                        .id("database-abort")
                                        .cursor_pointer()
                                        .text_color(p.danger)
                                        .child(
                                            radio.label("common", "stop", "Stop").to_uppercase(),
                                        )
                                        .on_click(cx.listener(|radio, _, _, _| {
                                            if let Some(database) = &radio.database {
                                                database.abort_add.store(true, Ordering::Relaxed);
                                            }
                                        })),
                                ),
                        ),
                )
                .child(
                    div()
                        .h(px(6.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(p.surface)
                        .child(
                            div()
                                .h_full()
                                .w(relative(done as f32 / total.max(1) as f32))
                                .bg(p.accent),
                        ),
                )
        }))
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .gap(px(16.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .when(count > 0, |column| {
                            column.child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.accent)
                                    .child(
                                        text(radio, "totalFound", "Total {{count}} radios found.")
                                            .replace("{{count}}", &count.to_string())
                                            .to_uppercase(),
                                    ),
                            )
                        })
                        .when(database.has_next, |column| {
                            column.child(
                                div()
                                    .flex()
                                    .gap(px(8.))
                                    .text_size(px(10.))
                                    .text_color(p.muted)
                                    .child(text(
                                        radio,
                                        "moreAvailable",
                                        "More results available...",
                                    ))
                                    .child(
                                        div()
                                            .id("database-load-all")
                                            .cursor_pointer()
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(p.accent)
                                            .child(format!(
                                                "[{}]",
                                                text(radio, "loadAll", "LOAD ALL")
                                            ))
                                            .on_click(cx.listener(|radio, _, window, cx| {
                                                radio.database_fetch(true, true, window, cx)
                                            })),
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            div()
                                .id("database-cancel")
                                .px(px(16.))
                                .py(px(8.))
                                .cursor_pointer()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(text(radio, "cancel", "Cancel"))
                                .on_click(cx.listener(|radio, _, _, cx| radio.close_database(cx))),
                        )
                        .child(
                            div()
                                .id("database-add")
                                .px(px(28.))
                                .py(px(8.))
                                .rounded_lg()
                                .font_weight(FontWeight::BOLD)
                                .map(|button| {
                                    if enabled {
                                        button
                                            .bg(p.accent)
                                            .text_color(p.primary)
                                            .shadow_lg()
                                            .cursor_pointer()
                                            .hover(|style| style.bg(alpha(p.accent, 0.85)))
                                    } else {
                                        button.bg(p.surface).text_color(p.subtle)
                                    }
                                })
                                .child(button)
                                .on_click(cx.listener(|radio, _, _, cx| radio.database_add(cx))),
                        ),
                ),
        )
}

/// The dialog; `right` keeps it clear of the in-app browser.
pub fn view(
    radio: &Radio,
    window: &Window,
    right: f32,
    cx: &Context<Radio>,
) -> Option<Stateful<Div>> {
    let database = radio.database.as_ref()?;
    let p = &radio.palette;
    let count = database.results.len();
    let all = count > 0 && database.checked.len() == count;
    let viewport = window.viewport_size();
    let has_country = radio.database_choice(COUNTRY, cx).is_some();

    let card = div()
        .w_full()
        .max_w(px(768.))
        .h(viewport.height * 0.9)
        .flex()
        .flex_col()
        .rounded_xl()
        .overflow_hidden()
        .bg(p.secondary)
        .border_1()
        .border_color(p.border)
        .shadow_lg()
        .child(
            div()
                .px(px(20.))
                .py(px(14.))
                .flex()
                .flex_shrink_0()
                .justify_between()
                .items_center()
                .bg(p.surface)
                .border_b_1()
                .border_color(p.border)
                .child(
                    div()
                        .text_size(px(17.))
                        .font_weight(FontWeight::BOLD)
                        .child(text(radio, "title", "Search from Radio Database")),
                )
                .child(
                    div()
                        .id("database-close")
                        .p(px(4.))
                        .cursor_pointer()
                        .child(icon("x", 18., p.muted))
                        .on_click(cx.listener(|radio, _, _, cx| radio.close_database(cx))),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .p(px(20.))
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .flex_shrink_0()
                        .child(div().flex_1().min_w_0().child(Input::new(&database.query)))
                        .child(
                            div()
                                .id("database-search")
                                .px(px(20.))
                                .flex()
                                .items_center()
                                .rounded_lg()
                                .bg(p.accent)
                                .text_color(p.primary)
                                .font_weight(FontWeight::BOLD)
                                .cursor_pointer()
                                .hover(|style| style.bg(alpha(p.accent, 0.85)))
                                .child(if database.searching {
                                    text(radio, "searching", "Searching...")
                                } else {
                                    text(radio, "searchButton", "Search")
                                })
                                .on_click(cx.listener(|radio, _, window, cx| {
                                    radio.database_search(false, window, cx)
                                })),
                        ),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .gap(px(6.))
                        .flex_shrink_0()
                        .children(database.filters.iter().enumerate().map(|(index, filter)| {
                            div().flex_1().min_w_0().child(
                                Select::new(filter)
                                    .small()
                                    .disabled(index == STATE && !has_country),
                            )
                        })),
                )
                .child(
                    div()
                        .mt(px(10.))
                        .mb(px(14.))
                        .px(px(4.))
                        .flex()
                        .gap(px(16.))
                        .flex_shrink_0()
                        .child(
                            option(
                                radio,
                                "database-verified",
                                text(radio, "onlyVerified", "Only Verified"),
                                database.only_verified,
                            )
                            .on_click(cx.listener(|radio, _, window, cx| {
                                if let Some(database) = &mut radio.database {
                                    database.only_verified = !database.only_verified;
                                }
                                radio.database_changed(window, cx);
                            })),
                        )
                        .child(
                            option(
                                radio,
                                "database-broken",
                                text(radio, "hideBroken", "Hide Broken"),
                                database.hide_broken,
                            )
                            .on_click(cx.listener(|radio, _, window, cx| {
                                if let Some(database) = &mut radio.database {
                                    database.hide_broken = !database.hide_broken;
                                }
                                radio.database_changed(window, cx);
                            })),
                        ),
                )
                .when(count > 0, |body| {
                    body.child(
                        div()
                            .mb(px(10.))
                            .px(px(4.))
                            .flex()
                            .flex_shrink_0()
                            .justify_between()
                            .items_center()
                            .child(
                                div()
                                    .id("database-all")
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .cursor_pointer()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.muted)
                                    .child(checkbox(radio, all, 16.))
                                    .child(text(radio, "selectAll", "Select All"))
                                    .on_click(cx.listener(move |radio, _, _, cx| {
                                        if let Some(database) = &mut radio.database {
                                            if database.adding.is_some() {
                                                return;
                                            }
                                            database.checked = if all {
                                                HashSet::new()
                                            } else {
                                                database
                                                    .results
                                                    .iter()
                                                    .map(|s| s.stationuuid.clone())
                                                    .collect()
                                            };
                                            cx.notify();
                                        }
                                    })),
                            )
                            .child(
                                div()
                                    .text_size(px(11.))
                                    .font_weight(FontWeight::BOLD)
                                    .text_color(p.accent)
                                    .child(
                                        text(radio, "selected", "{{count}} Selected")
                                            .replace("{{count}}", &database.checked.len().to_string()),
                                    ),
                            ),
                    )
                })
                .child(results(radio, cx))
                .child(footer(radio, cx)),
        );

    Some(
        div()
            .id("database")
            .absolute()
            .top_0()
            .bottom_0()
            .left_0()
            .right(px(right))
            .p(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000080))
            .occlude()
            .on_key_down(cx.listener(|radio, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    radio.close_database(cx);
                }
            }))
            .child(card),
    )
}

/// Asks before the first request goes to the third-party database.
pub fn confirm(radio: &Radio, cx: &Context<Radio>) -> Option<Stateful<Div>> {
    if !radio.database_confirm {
        return None;
    }
    let p = &radio.palette;
    let label = |key: &str, fallback: &'static str| radio.label("app", key, fallback);
    let button = |id: &'static str, content: SharedString| {
        div()
            .id(id)
            .px(px(16.))
            .py(px(8.))
            .rounded_lg()
            .cursor_pointer()
            .font_weight(FontWeight::SEMIBOLD)
            .child(content)
    };
    Some(
        div()
            .id("database-confirm")
            .absolute()
            .inset_0()
            .p(px(16.))
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000099))
            .occlude()
            .child(
                div()
                    .w_full()
                    .max_w(px(420.))
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .rounded_xl()
                    .bg(p.secondary)
                    .border_1()
                    .border_color(p.border)
                    .shadow_lg()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(icon("circle-alert", 20., rgb(0xf59e0b)))
                            .child(
                                div()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::BOLD)
                                    .child(label("thirdPartyApiTitle", "3rd Party Radio Database")),
                            ),
                    )
                    .child(div().text_color(p.muted).child(label(
                        "thirdPartyApiMsg",
                        "This search uses radio-browser.info, a third-party service.",
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .justify_end()
                            .gap(px(8.))
                            .child(
                                button("confirm-website", label("visitWebsite", "Visit Website"))
                                    .text_color(p.accent)
                                    .on_click(|_, _, cx| {
                                        cx.open_url("https://www.radio-browser.info")
                                    }),
                            )
                            .child(
                                button("confirm-cancel", radio.label("apiSearch", "cancel", "Cancel"))
                                    .text_color(p.muted)
                                    .on_click(cx.listener(|radio, _, _, cx| {
                                        radio.database_confirm = false;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                button("confirm-accept", label("thirdPartyApiConfirm", "Continue"))
                                    .bg(p.accent)
                                    .text_color(p.primary)
                                    .on_click(cx.listener(|radio, _, window, cx| {
                                        radio.database_confirm = false;
                                        radio.open_database(window, cx);
                                    })),
                            ),
                    ),
            ),
    )
}
