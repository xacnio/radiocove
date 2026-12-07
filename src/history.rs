use std::time::{Duration, Instant};

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use gpui_component::{
    button::{Button, ButtonVariants},
    input::Input,
    menu::{ContextMenuExt, DropdownMenu, PopupMenuItem},
};
use crate::backend::{player::types::PlaybackStatus, recognition};
use serde_json::Value;

use crate::{
    shared,
    visuals::{alpha, icon},
    Radio,
};

impl History {
    pub fn cancel_press(&mut self) {
        self.held = false;
    }
}

#[derive(Default)]
pub struct History {
    entries: Vec<Value>,
    error: Option<String>,
    confirming_clear: bool,
    days: Option<i64>,
    source: Option<&'static str>,
    station: Option<String>,
    sort: Sort,
    pub busy: bool,
    /// The running identification, and a counter that outdates its result.
    task: Option<tokio::task::AbortHandle>,
    generation: u64,
    /// The last title the stream itself sent.
    stream_title: Option<String>,
    pub status: Option<SharedString>,
    next_attempt: Option<Instant>,
    /// Identify result card (opened by the identify button or an auto-match toast).
    modal: bool,
    outcome: Option<Outcome>,
    last_found: Option<(String, String)>,
    press: u64,
    held: bool,
    /// When the running identification started (drives the button's heartbeat).
    pub since: Option<Instant>,
    pub phase: std::sync::Arc<std::sync::Mutex<&'static str>>,
    pub hovered: bool,
    /// The last song a recognition found for the current station.
    pub shazam: Option<Value>,
}

enum Outcome {
    Found(Value),
    NotFound,
    Failed,
    Api(String),
}

#[derive(Clone, Copy, Default, PartialEq)]
enum Sort {
    #[default]
    Newest,
    Oldest,
    Title,
    Artist,
}

pub fn refresh(radio: &mut Radio) {
    let Some(directory) = shared::data_directory() else {
        return;
    };
    match recognition::history_file(&directory).read() {
        Ok(entries) => {
            radio.history.entries = entries;
            radio.history.error = None;
        }
        Err(error) => radio.history.error = Some(error.to_string()),
    }
}

pub fn auto_tick(radio: &mut Radio, cx: &mut Context<Radio>) {
    if radio.settings.auto_identify
        && !radio.history.busy
        && radio
            .history
            .next_attempt
            .is_none_or(|time| time <= Instant::now())
    {
        identify(radio, false, cx);
    }
}

/// A click identifies or ends auto mode; holding 600 ms toggles auto mode.
pub fn press(radio: &mut Radio, cx: &mut Context<Radio>) {
    if radio.status != PlaybackStatus::Playing && !radio.settings.auto_identify {
        return;
    }
    radio.history.press += 1;
    radio.history.held = true;
    let token = radio.history.press;
    cx.spawn(async move |this, cx| {
        cx.background_executor()
            .timer(Duration::from_millis(600))
            .await;
        let _ = this.update(cx, |radio, cx| {
            if radio.history.held && radio.history.press == token {
                radio.history.held = false;
                let enabled = !radio.settings.auto_identify;
                radio.save_settings(|settings| settings.auto_identify = enabled);
                if enabled {
                    radio.history.next_attempt = None;
                    auto_tick(radio, cx);
                } else {
                    cancel(radio);
                }
                cx.notify();
            }
        });
    })
    .detach();
}

pub fn release(radio: &mut Radio, cx: &mut Context<Radio>) {
    if !radio.history.held {
        return;
    }
    radio.history.held = false;
    if radio.settings.auto_identify {
        radio.save_settings(|settings| settings.auto_identify = false);
        cancel(radio);
        cx.notify();
    } else {
        identify(radio, true, cx);
    }
}

pub fn show_song(radio: &mut Radio, song: Value) {
    radio.history.outcome = Some(Outcome::Found(song));
    radio.history.modal = true;
}

pub fn has_details(radio: &Radio) -> bool {
    matches!(radio.history.outcome, Some(Outcome::Found(_))) || radio.enriched.is_some()
}

/// Reopens the last match, else shows the metadata lookup.
pub fn open_cover(radio: &mut Radio) {
    if let Some(song) = radio.history.shazam.clone() {
        radio.history.outcome = Some(Outcome::Found(song));
        radio.history.modal = true;
    } else if matches!(radio.history.outcome, Some(Outcome::Found(_))) {
        radio.history.modal = true;
    } else if let Some(song) = radio.enriched.clone() {
        show_song(radio, song);
    }
}

pub fn reset_song(radio: &mut Radio) {
    radio.history.last_found = None;
    radio.history.shazam = None;
    radio.history.stream_title = None;
    radio.history.outcome = None;
    cancel(radio);
}

/// Stops a running identification and forgets any cooldown.
fn cancel(radio: &mut Radio) {
    if let Some(task) = &radio.history.task {
        task.abort();
    }
    radio.history.generation += 1;
    radio.history.busy = false;
    radio.history.since = None;
    radio.history.status = None;
    radio.history.next_attempt = None;
}

pub fn identify(radio: &mut Radio, manual: bool, cx: &mut Context<Radio>) {
    if radio.history.busy || radio.status != PlaybackStatus::Playing {
        return;
    }
    let Some(station) = radio.selected.as_ref().map(|station| station.name.clone()) else {
        return;
    };
    let session = radio.session;
    radio.history.busy = true;
    radio.history.since = Some(Instant::now());
    *radio.history.phase.lock().unwrap() = "recording";
    if manual {
        radio.history.modal = true;
        radio.history.outcome = None;
    }
    radio.history.status = Some(radio.label("identify", "listening", "Listening..."));
    let phase = radio.history.phase.clone();
    let previous = radio.history.task.take();
    let request = radio.runtime.spawn(async move {
        // An aborted run releases the recognizer only once it is dropped.
        while previous.as_ref().is_some_and(|task| !task.is_finished()) {
            tokio::task::yield_now().await;
        }
        recognition::identify(move |name| {
            *phase.lock().unwrap() = name;
        })
        .await
    });
    radio.history.task = Some(request.abort_handle());
    let generation = radio.history.generation;

    cx.spawn(async move |this, cx| {
        let result = request
            .await
            .map_err(|error| error.to_string())
            .and_then(|result| result.map_err(|error| error.to_string()));
        let _ = this.update(cx, |radio, cx| {
            if radio.history.generation != generation {
                return;
            }
            if radio.session == session {
                radio.history.busy = false;
                radio.history.since = None;
            }
            let mut matched = false;
            // Automatic results never replace an open result card.
            let show = manual || !radio.history.modal;
            radio.history.status = if radio.session != session {
                None
            } else {
                match result {
                    Ok(Some(song)) if song["_error"].as_bool().unwrap_or(false) => {
                        if show {
                            radio.history.outcome = Some(Outcome::Api(
                                song["_message"].as_str().unwrap_or_default().to_owned(),
                            ));
                        }
                        Some(radio.label("identify", "apiError", "API Error"))
                    }
                    Ok(Some(song)) => {
                        matched = true;
                        radio.history.shazam = Some(song.clone());
                        radio.request_player_image(false, cx);
                        let title = song["title"].as_str().unwrap_or_default();
                        let artist = song["artist"].as_str().unwrap_or_default();
                        let description = format!("{artist} - {title}");
                        let key = (title.to_owned(), artist.to_owned());
                        if !manual && radio.history.last_found.as_ref() == Some(&key) {
                            if show {
                                radio.history.outcome = Some(Outcome::Found(song.clone()));
                            }
                        } else {
                            radio.history.last_found = Some(key);
                            radio.track = Some(description.clone());
                            if show {
                                radio.history.outcome = Some(Outcome::Found(song.clone()));
                            }
                            if !manual {
                                radio.toast(crate::toast::Toast::shazam(song.clone()), cx);
                            }
                            if let Some(directory) = shared::data_directory() {
                                let entry = recognition::history_entry(song, &station);
                                match recognition::save_song(&directory, entry) {
                                    Ok(entries) => radio.history.entries = entries,
                                    Err(error) => radio.history.error = Some(error.to_string()),
                                }
                            }
                        }
                        Some(description.into())
                    }
                    Ok(None) => {
                        if show {
                            radio.history.outcome = Some(Outcome::NotFound);
                        }
                        Some(radio.label("identify", "notFound", "No Match Found"))
                    }
                    Err(error) => {
                        if show {
                            radio.history.outcome = Some(Outcome::Failed);
                        }
                        Some(error.into())
                    }
                }
            };

            let cooldown = if matched {
                radio.settings.auto_identify_cooldown_success
            } else {
                radio.settings.auto_identify_cooldown_fail
            };
            if radio.session == session {
                radio.history.next_attempt =
                    Some(Instant::now() + Duration::from_secs(cooldown.max(1).into()));
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

/// A new stream title ends the recognised song; true if a match was dropped.
pub fn stream_title(radio: &mut Radio, title: Option<&str>) -> bool {
    let Some(title) = title else { return false };
    let previous = radio.history.stream_title.replace(title.to_owned());
    previous.is_some_and(|previous| previous != title) && radio.history.shazam.take().is_some()
}

pub fn cover_url(song: &Value) -> Option<String> {
    let apple = song["apple_music"]["artwork"]["url"]
        .as_str()
        .map(|url| url.replace("{w}", "300").replace("{h}", "300"));
    [
        song["cover"].as_str().map(str::to_owned),
        song["spotify"]["album"]["images"][0]["url"]
            .as_str()
            .map(str::to_owned),
        apple,
    ]
    .into_iter()
    .flatten()
    .find(|url| !url.is_empty())
}

pub fn identify_modal(radio: &Radio, cx: &Context<Radio>) -> Option<Div> {
    if !radio.history.modal {
        return None;
    }
    let p = &radio.palette;
    let label = |key, fallback| radio.label("identify", key, fallback);
    let badge = |tint: Rgba, symbol: &'static str, color: Rgba| {
        div()
            .size(px(64.))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(alpha(tint, 0.1))
            .child(icon(symbol, 28., color))
    };
    let card = |song: &Value, tag: Option<&'static str>| -> Div {
                let text = |key: &str| {
                    song[key]
                        .as_str()
                        .filter(|text| !text.is_empty())
                        .map(str::to_owned)
                };
                let cover = cover_url(song)
                    .or_else(|| {
                        radio
                            .enriched
                            .as_ref()
                            .and_then(|item| item["cover"].as_str().map(str::to_owned))
                    })
                    .as_deref()
                    .and_then(crate::artwork::image_source);
                let link = text("song_link");
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .px_5()
                    .pb_5()
                    .children(tag.map(|tag| {
                        div()
                            .text_size(px(9.))
                            .font_weight(FontWeight::BLACK)
                            .text_color(alpha(p.accent, 0.8))
                            .child(tag.to_uppercase())
                    }))
                    .child(match cover {
                        Some(source) => div()
                            .size(px(112.))
                            .rounded_xl()
                            .overflow_hidden()
                            .border_1()
                            .border_color(p.border)
                            .shadow_lg()
                            .child(img(source).size_full().object_fit(ObjectFit::Cover))
                            .into_any_element(),
                        None => div()
                            .size(px(112.))
                            .rounded_xl()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(alpha(p.accent, 0.1))
                            .child(icon("music", 36., alpha(p.accent, 0.6)))
                            .into_any_element(),
                    })
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child(text("title").unwrap_or_else(|| {
                                        label("unknownSong", "Unknown Song").to_string()
                                    })),
                            )
                            .child(
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(p.accent)
                                    .child(text("artist").unwrap_or_else(|| {
                                        label("unknownArtist", "Unknown Artist").to_string()
                                    })),
                            )
                            .children(text("album").map(|album| {
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_size(px(10.))
                                    .text_color(alpha(p.text, 0.7))
                                    .child(album)
                            }))
                            .children(text("release_date").map(|date| {
                                div()
                                    .max_w_full()
                                    .truncate()
                                    .text_size(px(10.))
                                    .text_color(alpha(p.text, 0.5))
                                    .child(date)
                            })),
                    )
                    .children(link.map(|link| {
                        div()
                            .id("identify-listen")
                            .mt_1()
                            .px_3()
                            .py(px(6.))
                            .rounded_full()
                            .cursor_pointer()
                            .bg(alpha(p.accent, 0.1))
                            .border_1()
                            .border_color(alpha(p.accent, 0.2))
                            .text_color(p.accent)
                            .text_size(px(10.))
                            .font_weight(FontWeight::BOLD)
                            .hover(|style| style.bg(alpha(p.accent, 0.2)))
                            .child(label("listen", "Listen").to_uppercase())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.history.modal = false;
                                this.open_browser(Some(&link), window, cx)
                            }))
                    }))
    };
    let body = if radio.history.busy {
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap_3()
            .px_5()
            .pb_6()
            .pt_2()
            .child(
                div()
                    .size(px(64.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(alpha(p.accent, 0.1))
                    .child(
                        div()
                            .size(px(32.))
                            .rounded_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(alpha(p.accent, 0.2))
                            .child(div().size(px(16.)).rounded_full().bg(p.accent)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .child(label("listening", "Listening...")),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(alpha(p.text, 0.5))
                            .child(label("wait", "Please wait...")),
                    ),
            )
    } else {
        match &radio.history.outcome {
            Some(Outcome::Api(message)) => div()
                .flex()
                .flex_col()
                .items_center()
                .gap_3()
                .px_5()
                .pb_5()
                .child(badge(p.danger, "x", p.danger))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .child(label("apiError", "API Error")),
                        )
                        .child(
                            div()
                                .text_size(px(10.))
                                .text_center()
                                .text_color(p.subtle)
                                .child(message.clone()),
                        ),
                ),
            Some(Outcome::Found(song)) => {
                let lookup = radio.enriched.as_ref().filter(|item| *item != song);
                let both = lookup.is_some() && radio.history.shazam.is_some();
                div().child(div()
                    .id("identify-body")
                    .max_h(px(560.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .child(card(song, both.then_some("Shazam")))
                    .children(lookup.filter(|_| both).map(|item| {
                        div()
                            .flex()
                            .flex_col()
                            .child(div().mx_5().mb_4().h(px(1.)).bg(alpha(p.border, 0.8)))
                            .child(card(item, Some("iTunes")))
                    })))
            }
            outcome => {
                let failed = matches!(outcome, Some(Outcome::Failed));
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap_3()
                    .px_5()
                    .pb_6()
                    .child(badge(p.surface, "headphones", alpha(p.subtle, 0.6)))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child(if failed {
                                        label("errorOccurred", "Error Occurred")
                                    } else {
                                        label("notFoundTitle", "Song Not Found")
                                    }),
                            )
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_center()
                                    .text_color(alpha(p.text, 0.7))
                                    .child(if failed {
                                        label(
                                            "identificationError",
                                            "An error occurred during identification.",
                                        )
                                    } else {
                                        label(
                                            "identificationFailed",
                                            "The playing song could not be identified. Try again.",
                                        )
                                    }),
                            ),
                    )
            }
        }
    };

    Some(
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x000000d9))
            .child(
                div()
                    .w(px(260.))
                    .rounded(px(16.))
                    .overflow_hidden()
                    .bg(p.secondary)
                    .border_1()
                    .border_color(p.border)
                    .shadow_2xl()
                    .child(
                        div().flex().justify_end().p_3().pb_0().child(
                            div()
                                .id("close-identify")
                                .size(px(28.))
                                .rounded_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .bg(p.surface)
                                .hover(|style| style.bg(p.hover))
                                .child(icon("x", 12., p.subtle))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.history.modal = false;
                                    cx.notify();
                                })),
                        ),
                    )
                    .child(body),
            ),
    )
}

fn filter_button(
    radio: &Radio,
    id: &'static str,
    symbol: &'static str,
    title: SharedString,
    active: bool,
) -> Button {
    let p = &radio.palette;
    let tint = if active { p.accent } else { p.subtle };
    Button::new(id)
        .cursor_pointer()
        .ghost()
        .h(px(34.))
        .px(px(12.))
        .rounded_lg()
        .bg(if active { alpha(p.accent, 0.1) } else { p.surface })
        .border_1()
        .border_color(if active { alpha(p.accent, 0.4) } else { p.border })
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if active { p.accent } else { p.text })
                .child(icon(symbol, 13., tint))
                .child(div().max_w(px(150.)).truncate().child(title))
                .child(icon("chevron-down", 12., alpha(tint, 0.8))),
        )
}

fn filters(radio: &Radio, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    let caption = |key, fallback| radio.label("identified_songs", key, fallback);
    let dates = [
        (None, caption("allTime", "All Time")),
        (Some(1), caption("today", "Today")),
        (Some(7), caption("thisWeek", "This Week")),
        (Some(30), caption("thisMonth", "This Month")),
    ];
    let stations: std::collections::BTreeSet<_> = radio
        .history
        .entries
        .iter()
        .filter_map(|song| song["station_name"].as_str())
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    let station_options: Vec<_> = std::iter::once(None)
        .chain(stations.into_iter().map(Some))
        .collect();
    let all_stations = caption("allRadios", "All Radios");
    let sources = [
        (None, caption("allSources", "All Sources")),
        (Some("Shazam"), "Shazam".into()),
        (Some("iTunes"), "iTunes".into()),
    ];
    let order = [
        (Sort::Newest, caption("newest", "Newest")),
        (Sort::Oldest, caption("oldest", "Oldest")),
        (Sort::Title, caption("titleAZ", "Title (A-Z)")),
        (Sort::Artist, caption("artistAZ", "Artist (A-Z)")),
    ];
    let days = radio.history.days;
    let selected_station = radio.history.station.clone();
    let source = radio.history.source;
    let sort = radio.history.sort;
    let owner = cx.entity().downgrade();

    let for_date = owner.clone();
    let date_menu = filter_button(
        radio,
        "history-period",
        "calendar",
        dates
            .iter()
            .find(|(value, _)| *value == days)
            .unwrap_or(&dates[0])
            .1
            .clone(),
        days.is_some(),
    )
    .dropdown_menu(move |menu, _, _| {
        dates.iter().fold(menu, |menu, (value, label)| {
            let selected = *value;
            let owner = for_date.clone();
            menu.item(
                PopupMenuItem::new(label.clone())
                    .checked(days == selected)
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.history.days = selected;
                            cx.notify();
                        });
                    }),
            )
        })
    });

    let for_station = owner.clone();
    let station_menu = filter_button(
        radio,
        "history-station",
        "filter",
        selected_station
            .clone()
            .map_or_else(|| all_stations.clone(), Into::into),
        selected_station.is_some(),
    )
    .dropdown_menu(move |menu, _, _| {
        station_options.iter().fold(menu, |menu, station| {
            let checked = selected_station == *station;
            let station = station.clone();
            let owner = for_station.clone();
            menu.item(
                PopupMenuItem::new(
                    station
                        .clone()
                        .map_or_else(|| all_stations.clone(), Into::into),
                )
                .checked(checked)
                .on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        this.history.station = station.clone();
                        cx.notify();
                    });
                }),
            )
        })
    });

    let for_source = owner.clone();
    let source_menu = filter_button(
        radio,
        "history-source",
        "search",
        sources
            .iter()
            .find(|(value, _)| *value == source)
            .unwrap_or(&sources[0])
            .1
            .clone(),
        source.is_some(),
    )
    .dropdown_menu(move |menu, _, _| {
        sources.iter().fold(menu, |menu, (value, label)| {
            let selected = *value;
            let owner = for_source.clone();
            menu.item(
                PopupMenuItem::new(label.clone())
                    .checked(source == selected)
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.history.source = selected;
                            cx.notify();
                        });
                    }),
            )
        })
    });

    let sort_menu = filter_button(
        radio,
        "history-order",
        "arrow-down-a-z",
        order
            .iter()
            .find(|(value, _)| *value == sort)
            .unwrap_or(&order[0])
            .1
            .clone(),
        false,
    )
    .dropdown_menu_with_anchor(Corner::TopRight, move |menu, _, _| {
        order.iter().fold(menu, |menu, (value, label)| {
            let selected = *value;
            let owner = owner.clone();
            menu.item(
                PopupMenuItem::new(label.clone())
                    .checked(sort == selected)
                    .on_click(move |_, _, cx| {
                        let _ = owner.update(cx, |this, cx| {
                            this.history.sort = selected;
                            cx.notify();
                        });
                    }),
            )
        })
    });

    div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap_2()
        .child(
            div().flex_1().min_w(px(180.)).child(
                Input::new(&radio.search)
                    .h(px(34.))
                    .rounded_lg()
                    .bg(p.surface)
                    .text_size(px(12.))
                    .prefix(icon("search", 14., p.subtle)),
            ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                .child(date_menu)
                .child(station_menu)
                .child(source_menu)
                .child(sort_menu),
        )
}

pub fn render(radio: &Radio, cx: &Context<Radio>) -> impl IntoElement {
    let p = &radio.palette;
    let label = |key, fallback| radio.label("identified_songs", key, fallback);
    let query = radio.search.read(cx).value().trim().to_lowercase();
    let field = |song: &Value, key: &str| song[key].as_str().unwrap_or_default().to_owned();
    let mut entries: Vec<_> = radio
        .history
        .entries
        .iter()
        .filter(|song| {
            ["title", "artist"]
                .iter()
                .any(|key| field(song, key).to_lowercase().contains(&query))
                && radio.history.days.is_none_or(|days| {
                    recognition::days_since(&field(song, "found_at"))
                        .is_some_and(|age| (0..days).contains(&age))
                })
                && radio
                    .history
                    .station
                    .as_deref()
                    .is_none_or(|name| field(song, "station_name") == name)
                && radio
                    .history
                    .source
                    .is_none_or(|source| field(song, "source").contains(source))
        })
        .collect();

    match radio.history.sort {
        Sort::Newest => entries.sort_by_cached_key(|song| {
            std::cmp::Reverse(recognition::song_timestamp(&field(song, "found_at")))
        }),
        Sort::Oldest => {
            entries.sort_by_cached_key(|song| recognition::song_timestamp(&field(song, "found_at")))
        }
        Sort::Title => entries.sort_by_cached_key(|song| field(song, "title").to_lowercase()),
        Sort::Artist => entries.sort_by_cached_key(|song| field(song, "artist").to_lowercase()),
    }

    div()
        .flex()
        .flex_col()
        .min_w_0()
        .min_h_0()
        .flex_1()
        .h_full()
        .bg(p.primary)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .px_6()
                .py_4()
                .flex_shrink_0()
                .border_b_1()
                .border_color(p.border)
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::EXTRA_BOLD)
                                .child(label("title", "Identified Songs").to_uppercase()),
                        )
                        .children((!radio.history.entries.is_empty()).then(|| {
                            Button::new("clear-history")
                                .cursor_pointer()
                                .ghost()
                                .h(px(30.))
                                .rounded_lg()
                                .px_3()
                                .bg(p.surface)
                                .text_color(p.subtle)
                                .text_size(px(12.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(icon("trash-2", 13., p.subtle))
                                        .child(label("clearHistory", "Clear History")),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.history.confirming_clear = true;
                                    cx.notify();
                                }))
                        })),
                )
                .child(filters(radio, cx))
                .children(
                    radio
                        .history
                        .error
                        .as_ref()
                        .map(|error| div().text_xs().text_color(p.danger).child(error.clone())),
                )
                .children(radio.history.confirming_clear.then(|| {
                    div()
                        .rounded_lg()
                        .bg(p.secondary)
                        .p_3()
                        .child(label(
                            "clearHistoryConfirmDesc",
                            "Clear all song identification history?",
                        ))
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .pt_2()
                                .child(
                                    radio
                                        .action("cancel-clear", label("cancel", "Cancel"), p.muted)
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.history.confirming_clear = false;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    radio
                                        .action(
                                            "confirm-clear",
                                            label("yesClear", "Yes, Clear"),
                                            p.danger,
                                        )
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            if let Some(directory) = shared::data_directory() {
                                                match recognition::history_file(&directory)
                                                    .replace(&Vec::new())
                                                {
                                                    Ok(()) => this.history.entries.clear(),
                                                    Err(error) => {
                                                        this.history.error = Some(error.to_string())
                                                    }
                                                }
                                            }
                                            this.history.confirming_clear = false;
                                            cx.notify();
                                        })),
                                ),
                        )
                })),
        )
        .child(
            div()
                .id("history-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .px_4()
                .py_2()
                .when(entries.is_empty(), |body| {
                    body.child(
                        div()
                            .size_full()
                            .min_h(px(160.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .text_color(p.subtle)
                            .child(icon("history", 28., p.subtle))
                            .child(if radio.history.entries.is_empty() {
                                label("noSongsFound", "No songs found yet")
                            } else {
                                label("noResults", "No results found")
                            }),
                    )
                })
                .children(
                    entries
                        .into_iter()
                        .enumerate()
                        .map(|(index, song)| history_row(radio, song, index, cx)),
                ),
        )
}

fn history_row(radio: &Radio, song: &Value, index: usize, cx: &Context<Radio>) -> impl IntoElement {
    let p = &radio.palette;
    let field = |key: &str| song[key].as_str().unwrap_or_default().to_owned();
    let mut sources = song["sources"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|source| {
            Some((
                source["name"].as_str()?.to_owned(),
                source["link"].as_str()?.to_owned(),
            ))
        })
        .collect::<Vec<_>>();
    if sources.is_empty() {
        sources.push((field("source"), field("song_link")));
    }
    sources.retain(|(_, link)| {
        url::Url::parse(link).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
    });
    let station = field("station_name");
    let timestamp = field("found_at");
    let age = relative_time(radio, &timestamp);
    let owner = cx.entity().downgrade();
    let to_delete = song.clone();
    let remove = radio.label("identified_songs", "removeFromList", "Remove from List");

    div()
        .id(index)
        .h(px(72.))
        .px_1()
        .rounded_lg()
        .flex()
        .items_center()
        .gap_4()
        .hover(|row| row.bg(alpha(p.surface, 0.6)))
        .child(radio.artwork(
            Some(&crate::backend::stations::Station {
                favicon: field("cover"),
                ..Default::default()
            }),
            48.,
            false,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .font_weight(FontWeight::BOLD)
                        .text_size(px(14.))
                        .truncate()
                        .child(field("title")),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .text_color(p.subtle)
                        .truncate()
                        .child(field("artist")),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .children(
                    sources
                        .into_iter()
                        .enumerate()
                        .map(|(index, (name, link))| {
                            div()
                                .id(("listen", index))
                                .h(px(28.))
                                .px_2()
                                .rounded_md()
                                .flex()
                                .items_center()
                                .gap_1()
                                .text_color(p.accent)
                                .text_size(px(10.))
                                .font_weight(FontWeight::BOLD)
                                .bg(alpha(p.accent, 0.06))
                                .border_1()
                                .border_color(alpha(p.accent, 0.15))
                                .cursor_pointer()
                                .hover(|row| row.bg(alpha(p.accent, 0.14)))
                                .child(icon("external-link", 11., p.accent))
                                .child(name)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.open_browser(Some(&link), window, cx)
                                }))
                        }),
                ),
        )
        .child(
            div()
                .w(px(105.))
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.))
                .text_size(px(10.))
                .text_color(p.subtle)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(icon("radio", 11., p.subtle))
                        .child(div().truncate().child(station)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_1()
                        .child(icon("history", 11., p.subtle))
                        .child(div().truncate().child(age)),
                ),
        )
        .context_menu(move |menu, _, _| {
            let owner = owner.clone();
            let entry = to_delete.clone();
            menu.item(
                PopupMenuItem::new(remove.clone()).on_click(move |_, _, cx| {
                    let _ = owner.update(cx, |this, cx| {
                        if let Some(directory) = shared::data_directory() {
                            match recognition::delete_song(&directory, &entry) {
                                Ok(entries) => this.history.entries = entries,
                                Err(error) => this.history.error = Some(error.to_string()),
                            }
                        }
                        cx.notify();
                    });
                }),
            )
        })
}

fn relative_time(radio: &Radio, timestamp: &str) -> String {
    let Some(then) = recognition::song_timestamp(timestamp) else {
        return timestamp.to_owned();
    };
    let current = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let mins = (current - then).max(0) / 60_000;
    let (key, fallback, count) = match mins {
        0 => ("justNow", "just now", 0),
        1..=59 => ("minutesAgo", "{{count}} minutes ago", mins),
        60..=1439 => ("hoursAgo", "{{count}} hours ago", mins / 60),
        _ => ("daysAgo", "{{count}} days ago", mins / 1440),
    };
    radio
        .label("identified_songs", key, fallback)
        .replace("{{count}}", &count.to_string())
}

/// A ring that grows and fades every 1.4 s.
pub fn ping(radio: &Radio) -> Option<Div> {
    let since = radio.history.since?;
    let p = &radio.palette;
    let t = (since.elapsed().as_secs_f32() % 1.4) / 1.4;
    let eased = 1. - (1. - t).powi(3);
    let size = 20. + 12. * eased;
    Some(
        div()
            .absolute()
            .top(px((28. - size) / 2.))
            .left(px((28. - size) / 2.))
            .size(px(size))
            .rounded_full()
            .border_2()
            .border_color(alpha(p.accent, 0.5 * (1. - t)))
            .opacity(1.),
    )
}

pub fn phase_card(radio: &Radio) -> Option<Div> {
    if !radio.history.busy || !(radio.history.hovered || !radio.settings.auto_identify) {
        return None;
    }
    let p = &radio.palette;
    let (key, fallback, progress) = match *radio.history.phase.lock().unwrap() {
        "encoding" => ("analyzing", "Analyzing...", 0.5),
        "sending" => ("sending", "Sending...", 0.75),
        "recording" => ("listening", "Listening...", 0.25),
        _ => ("listening", "Listening...", 0.1),
    };
    Some(
        div()
            .absolute()
            .bottom(px(36.))
            .left(px(-46.))
            .w(px(120.))
            .p(px(10.))
            .rounded_lg()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(8.))
            .bg(p.secondary)
            .border_1()
            .border_color(alpha(p.accent, 0.2))
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(div().size(px(6.)).rounded_full().bg(p.accent))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.accent)
                            .child(radio.label("identify", key, fallback).to_uppercase()),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(px(6.))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(alpha(p.muted, 0.2))
                    .child(div().h_full().rounded_full().bg(p.accent).w(relative(progress))),
            )
            .child(
                div()
                    .text_size(px(7.5))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(alpha(p.subtle, 0.7))
                    .child(radio.label("identify", "clickToCancel", "CLICK TO CANCEL")),
            ),
    )
}
