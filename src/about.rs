use std::time::Duration;

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use serde_json::Value;

use crate::{
    toast::Toast,
    update::{self, After, Update},
    visuals::{alpha, icon},
    Radio,
};

const REPOSITORY: &str = "xacnio/radiocove";
/// Newest release that did not record which version's notes had been shown.
const BEFORE_WHATS_NEW_SETTING: &str = "1.3.1";
const GREEN: u32 = 0x22c55e;
pub const SPONSOR_URL: &str = "https://github.com/sponsors/xacnio";
pub const PINK: Rgba = Rgba { r: 0.957, g: 0.447, b: 0.714, a: 1. };

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Status {
    #[default]
    Idle,
    Loading,
    Found,
    Latest,
    Error,
}

pub struct Release {
    title: String,
    date: String,
    body: String,
}

#[derive(Clone, Copy, PartialEq, Default)]
enum Phase {
    #[default]
    Offered,
    Downloading(u8),
    Ready,
}

#[derive(Default)]
pub struct About {
    status: Status,
    phase: Phase,
    update: Option<Update>,
    whats_new: Vec<Release>,
    history_open: bool,
    history: Option<Vec<Release>>,
    loading_history: bool,
}

/// True for an installed MSIX/AppX package, which the Store keeps up to date.
pub fn packaged() -> bool {
    #[cfg(windows)]
    {
        extern "system" {
            fn GetCurrentPackageFullName(length: *mut u32, full_name: *mut u16) -> u32;
        }
        let mut length: u32 = 0;
        unsafe { GetCurrentPackageFullName(&mut length, std::ptr::null_mut()) != 15700 }
    }
    #[cfg(not(windows))]
    false
}

/// Keeps the changelog and drops the download table and CI footer around it.
fn clean(body: &str) -> String {
    let body = body.replace('\r', "");
    if let Some((_, rest)) = body.split_once("### 📝 What's New") {
        let rest = rest.trim_start();
        let end = [rest.find("\n---"), rest.find("###")].into_iter().flatten().min();
        let changes = rest[..end.unwrap_or(rest.len())].trim();
        if !changes.is_empty() {
            return changes.to_owned();
        }
    }
    let mut text = body.clone();
    if let Some(start) = text.find("### 📦 Download Links") {
        let end = text[start..].find("\n### ").map_or(text.len(), |end| start + end);
        text.replace_range(start..end, "");
    }
    let text = text[..text.find("\n---").unwrap_or(text.len())].trim();
    if text.is_empty() {
        body
    } else {
        text.to_owned()
    }
}

pub fn open(radio: &mut Radio) {
    radio.view = crate::View::Settings;
    radio.settings_page = crate::settings::Page::About;
}

pub fn check(radio: &mut Radio, announce: bool, cx: &mut Context<Radio>) {
    let busy = matches!(radio.about.phase, Phase::Downloading(_) | Phase::Ready);
    if radio.about.status == Status::Loading || busy || packaged() {
        return;
    }
    radio.about.status = Status::Loading;
    let request = radio.runtime.spawn(update::check());
    cx.spawn(async move |this, cx| {
        let result = request.await;
        let _ = this.update(cx, |radio, cx| {
            match result {
                Ok(Ok(Some(found))) => {
                    radio.about.status = Status::Found;
                    if announce {
                        let title = radio.label("settings", "updateAvailable", "New Update Available!");
                        let message = radio
                            .label("settings", "updateFound", "New version found: {{version}}")
                            .replace("{{version}}", &found.version);
                        radio.toast(Toast::update(title, message.into()), cx);
                    }
                    radio.about.update = Some(found);
                }
                Ok(Ok(None)) => radio.about.status = Status::Latest,
                Ok(Err(error)) => {
                    radio.about.status = Status::Error;
                    if !announce {
                        report(radio, &error, cx);
                    }
                }
                Err(_) => radio.about.status = Status::Error,
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

fn report(radio: &mut Radio, error: &anyhow::Error, cx: &mut Context<Radio>) {
    let title = radio.label("settings", "updateError", "Update Error");
    radio.toast(Toast::error(title, error.to_string().into()), cx);
}

fn download(radio: &mut Radio, window: &mut Window, cx: &mut Context<Radio>) {
    let Some(found) = radio.about.update.clone() else {
        return;
    };
    let Some(package) = found.package else {
        radio.open_browser(Some(&found.page), window, cx);
        return;
    };
    radio.about.phase = Phase::Downloading(0);
    let (progress, percents) = async_channel::unbounded();
    let task = radio.runtime.spawn(async move {
        let data = update::download(&package, progress).await?;
        tokio::task::spawn_blocking(move || update::install(&package, &found.version, data)).await?
    });
    cx.spawn(async move |this, cx| {
        while let Ok(percent) = percents.recv().await {
            let _ = this.update(cx, |radio, cx| {
                radio.about.phase = Phase::Downloading(percent);
                cx.notify();
            });
        }
        let result = task.await;
        let _ = this.update(cx, |radio, cx| {
            match result.map_err(anyhow::Error::from).and_then(|result| result) {
                Ok(After::Quit) => cx.quit(),
                Ok(After::Restart) => radio.about.phase = Phase::Ready,
                Err(error) => {
                    radio.about.phase = Phase::Offered;
                    report(radio, &error, cx);
                }
            }
            cx.notify();
        });
    })
    .detach();
    cx.notify();
}

fn release(item: &Value) -> Release {
    Release {
        title: item["name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .or(item["tag_name"].as_str())
            .unwrap_or_default()
            .to_owned(),
        date: item["published_at"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(10)
            .collect(),
        body: clean(item["body"].as_str().unwrap_or_default()),
    }
}

async fn releases() -> reqwest::Result<Value> {
    let url = format!("https://api.github.com/repos/{REPOSITORY}/releases");
    let response = update::client()?
        .get(url)
        .timeout(Duration::from_secs(15))
        .send()
        .await?
        .error_for_status()?;
    let body = response.bytes().await?;
    Ok(serde_json::from_slice(&body).unwrap_or_default())
}

/// Shows what changed since this install last ran, however it was updated.
pub fn announce_changes(radio: &mut Radio, existing_install: bool, cx: &mut Context<Radio>) {
    let current = env!("CARGO_PKG_VERSION");
    let seen = radio
        .settings
        .last_seen_version
        .clone()
        .or_else(|| existing_install.then(|| BEFORE_WHATS_NEW_SETTING.to_owned()));
    let seen = match seen {
        Some(seen) if update::numbers(current) > update::numbers(&seen) => update::numbers(&seen),
        Some(_) if radio.settings.last_seen_version.is_some() => return,
        _ => {
            radio.save_settings(|settings| settings.last_seen_version = Some(current.to_owned()));
            return;
        }
    };
    let request = radio.runtime.spawn(releases());
    cx.spawn(async move |this, cx| {
        // A failure keeps the stored version, so the next launch tries again.
        let Ok(Ok(Value::Array(items))) = request.await else {
            return;
        };
        let _ = this.update(cx, |radio, cx| {
            let current = update::numbers(current);
            let mut fresh: Vec<_> = items
                .iter()
                .filter(|item| item["draft"] != true && item["prerelease"] != true)
                .map(|item| (update::numbers(item["tag_name"].as_str().unwrap_or_default()), item))
                .filter(|(version, _)| *version > seen && *version <= current)
                .collect();
            fresh.sort_by(|a, b| b.0.cmp(&a.0));
            radio.about.whats_new = fresh.into_iter().map(|(_, item)| release(item)).collect();
            radio.save_settings(|settings| {
                settings.last_seen_version = Some(env!("CARGO_PKG_VERSION").to_owned())
            });
            cx.notify();
        });
    })
    .detach();
}

fn release_entry(radio: &Radio, release: &Release) -> Div {
    let p = &radio.palette;
    div()
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(release.title.clone()),
                )
                .child(
                    div()
                        .px_2()
                        .py(px(2.))
                        .rounded_lg()
                        .bg(alpha(p.accent, 0.1))
                        .text_size(px(10.))
                        .font_weight(FontWeight::BLACK)
                        .text_color(p.accent)
                        .child(release.date.clone()),
                ),
        )
        .child(
            div()
                .pl_3()
                .border_l_2()
                .border_color(alpha(p.border, 0.3))
                .child(notes(
                    radio,
                    if release.body.trim().is_empty() {
                        "No release notes."
                    } else {
                        &release.body
                    },
                )),
        )
}

pub fn whats_new(radio: &Radio, window_height: Pixels, cx: &Context<Radio>) -> Option<Stateful<Div>> {
    if radio.about.whats_new.is_empty() {
        return None;
    }
    let p = &radio.palette;
    let label = |key, fallback| radio.label("whatsNew", key, fallback);
    let dismiss = |this: &mut Radio, cx: &mut Context<Radio>| {
        this.about.whats_new.clear();
        cx.notify();
    };
    let header = div()
        .px_6()
        .py_5()
        .flex()
        .items_center()
        .gap_4()
        .bg(alpha(p.accent, 0.05))
        .border_b_1()
        .border_color(alpha(p.border, 0.5))
        .child(
            div()
                .size(px(48.))
                .flex_shrink_0()
                .rounded_2xl()
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(p.accent, 0.2))
                .child(icon("sparkles", 24., p.accent)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_size(px(16.))
                        .font_weight(FontWeight::BOLD)
                        .child(label("title", "What's New")),
                )
                .child(
                    div().text_xs().text_color(p.subtle).child(
                        label(
                            "subtitle",
                            "Here's what changed since you last opened Radiocove (v{{version}})",
                        )
                        .replace("{{version}}", env!("CARGO_PKG_VERSION")),
                    ),
                ),
        )
        .child(
            div()
                .id("whats-new-close")
                .p_2()
                .rounded_full()
                .cursor_pointer()
                .hover(|style| style.bg(p.hover))
                .child(icon("x", 20., p.subtle))
                .on_click(cx.listener(move |this, _, _, cx| dismiss(this, cx))),
        );
    let list = div()
        .id("whats-new-list")
        .max_h(window_height * 0.6)
        .overflow_y_scroll()
        .p_6()
        .flex()
        .flex_col()
        .gap_8()
        .children(radio.about.whats_new.iter().map(|release| release_entry(radio, release)));
    let button = div().px_6().pb_6().child(
        div()
            .id("whats-new-done")
            .w_full()
            .py_3()
            .rounded_xl()
            .flex()
            .justify_center()
            .cursor_pointer()
            .bg(p.accent)
            .hover(|style| style.opacity(0.9))
            .text_xs()
            .font_weight(FontWeight::BOLD)
            .text_color(rgb(0xffffff))
            .child(label("gotIt", "Got it"))
            .on_click(cx.listener(move |this, _, _, cx| dismiss(this, cx))),
    );
    Some(
        div()
            .id("whats-new")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .bg(alpha(rgb(0x000000), 0.8))
            .child(
                div()
                    .w_full()
                    .max_w(px(512.))
                    .flex()
                    .flex_col()
                    .rounded_2xl()
                    .overflow_hidden()
                    .bg(p.secondary)
                    .border_1()
                    .border_color(alpha(p.accent, 0.2))
                    .shadow_2xl()
                    .child(header)
                    .child(list)
                    .child(button),
            ),
    )
}

fn load_history(radio: &mut Radio, cx: &mut Context<Radio>) {
    if radio.about.history.is_some() || radio.about.loading_history {
        return;
    }
    radio.about.loading_history = true;
    let request = radio.runtime.spawn(releases());
    cx.spawn(async move |this, cx| {
        let result = request.await;
        let _ = this.update(cx, |radio, cx| {
            radio.about.history = Some(match result {
                Ok(Ok(Value::Array(items))) => items.iter().map(release).collect(),
                _ => Vec::new(),
            });
            radio.about.loading_history = false;
            cx.notify();
        });
    })
    .detach();
}

fn spinner(color: Rgba) -> AnyElement {
    svg()
        .path("icons/refresh-cw.svg")
        .size(px(14.))
        .flex_shrink_0()
        .text_color(color)
        .with_animation(
            "about-spin",
            Animation::new(Duration::from_secs(1)).repeat(),
            |svg, progress| svg.with_transformation(Transformation::rotate(percentage(progress))),
        )
        .into_any_element()
}

fn link_button(
    radio: &Radio,
    cx: &Context<Radio>,
    id: &'static str,
    symbol: &'static str,
    text: SharedString,
    url: &'static str,
) -> Stateful<Div> {
    let p = &radio.palette;
    div()
        .id(id)
        .group(id)
        .px_5()
        .py(px(10.))
        .rounded_xl()
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .bg(alpha(p.surface, 0.5))
        .border_1()
        .border_color(alpha(p.border, 0.3))
        .hover(|style| style.bg(p.hover))
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .child(icon(symbol, 16., p.text))
        .child(text)
        .child(
            icon("external-link", 12., p.text)
                .opacity(0.4)
                .group_hover(id, |style| style.opacity(1.)),
        )
        .on_click(cx.listener(move |this, _, window, cx| {
            this.open_browser(Some(url), window, cx)
        }))
}

fn section_title(radio: &Radio, symbol: &'static str, text: SharedString) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .child(icon(symbol, 14., radio.palette.accent))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::BLACK)
                .text_color(alpha(radio.palette.subtle, 0.6))
                .child(text.to_uppercase()),
        )
}

fn notes(radio: &Radio, text: &str) -> Div {
    crate::markdown::render(radio, text)
}

pub fn render(radio: &Radio, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    let label = |key, fallback| radio.label("settings", key, fallback);
    let about = &radio.about;
    let packaged = packaged();
    let green = rgb(GREEN);
    let update_open = about.update.as_ref().filter(|_| about.status == Status::Found);

    let check_text = match about.status {
        Status::Found => label("updateAvailable", "New Update Available!"),
        Status::Loading => label("checkingUpdates", "Checking..."),
        Status::Latest => label("updateLatest", "App is Up to Date"),
        _ => label("checkForUpdates", "Check for Updates"),
    };
    let check_button = div()
        .id("check-updates")
        .px_5()
        .py(px(10.))
        .rounded_xl()
        .flex()
        .items_center()
        .gap_2()
        .border_1()
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .map(|button| match about.status {
            Status::Found => button
                .bg(p.accent)
                .border_color(p.accent)
                .text_color(p.primary),
            Status::Loading => button
                .bg(p.active)
                .border_color(alpha(p.border, 0.3))
                .text_color(p.subtle),
            _ => button
                .cursor_pointer()
                .bg(alpha(p.surface, 0.5))
                .border_color(alpha(p.border, 0.3))
                .text_color(p.text)
                .hover(|style| style.bg(p.hover)),
        })
        .child(if about.status == Status::Loading {
            spinner(p.subtle)
        } else {
            icon(
                "refresh-cw",
                14.,
                if about.status == Status::Found {
                    p.primary
                } else {
                    p.text
                },
            )
            .into_any_element()
        })
        .child(check_text)
        .on_click(cx.listener(|this, _, _, cx| check(this, false, cx)));

    let hero = div()
        .relative()
        .overflow_hidden()
        .rounded(px(24.))
        .p_8()
        .flex()
        .flex_col()
        .items_center()
        .bg(alpha(p.secondary, 0.3))
        .border_1()
        .border_color(alpha(p.border, 0.5))
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .h(px(3.))
                .flex()
                .child(div().h_full().w(relative(0.5)).bg(linear_gradient(
                    90.,
                    linear_color_stop(alpha(p.accent, 0.), 0.),
                    linear_color_stop(alpha(p.accent, 0.5), 1.),
                )))
                .child(div().h_full().w(relative(0.5)).bg(linear_gradient(
                    90.,
                    linear_color_stop(alpha(p.accent, 0.5), 0.),
                    linear_color_stop(alpha(p.accent, 0.), 1.),
                ))),
        )
        .child(
            div()
                .size(px(96.))
                .mb_6()
                .rounded(px(35.))
                .border_4()
                .border_color(p.accent)
                .bg(p.accent)
                .shadow_2xl()
                .flex()
                .items_center()
                .justify_center()
                .overflow_hidden()
                .child(radio.icon(72.)),
        )
        .child(
            div()
                .text_size(px(24.))
                .font_weight(FontWeight::BLACK)
                .child("RADIOCOVE"),
        )
        .child(
            div()
                .mt_1()
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(alpha(p.accent, 0.8))
                .child(div().size(px(6.)).rounded_full().bg(green))
                .child(format!("STABLE V{}", env!("CARGO_PKG_VERSION"))),
        )
        .child(
            div()
                .w_full()
                .mt_8()
                .flex()
                .flex_wrap()
                .justify_center()
                .gap_3()
                .child(link_button(
                    radio,
                    cx,
                    "github",
                    "github",
                    "GitHub".into(),
                    "https://github.com/xacnio/radiocove",
                ))
                .child(link_button(
                    radio,
                    cx,
                    "website",
                    "globe",
                    label("website", "Website"),
                    "https://radiocove.xacnio.dev/",
                ))
                .child(link_button(
                    radio,
                    cx,
                    "android",
                    "smartphone",
                    label("androidApp", "Android App"),
                    "https://github.com/xacnio/radiocove-mobile",
                ))
                .children((!packaged).then_some(check_button)),
        )
        .children(packaged.then(|| {
            div()
                .mt_4()
                .text_size(px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.subtle)
                .child(label(
                    "updateManagedByStore",
                    "Updates for this installation are managed by Microsoft Store.",
                ))
        }))
        .children(update_open.map(|found| {
            let ready = about.phase == Phase::Ready;
            let downloading = match about.phase {
                Phase::Downloading(percent) => Some(percent),
                _ => None,
            };
            let button_text = if ready {
                label("installUpdate", "Install and Restart Now")
            } else if let Some(percent) = downloading {
                label("downloadingUpdate", "Downloading update... {{percent}}%")
                    .replace("{{percent}}", &percent.to_string())
                    .into()
            } else {
                label("downloadUpdate", "Download Update")
            };
            let ink = if downloading.is_some() { p.subtle } else { rgb(0x000000) };
            let release_notes = clean(&found.notes);
            div()
                .w_full()
                .mt_8()
                .overflow_hidden()
                .rounded_2xl()
                .bg(alpha(p.surface, 0.8))
                .border_1()
                .border_color(alpha(p.border, 0.4))
                .shadow_xl()
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .gap_4()
                        .p_6()
                        .bg(alpha(p.hover, 0.3))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::BLACK)
                                        .text_color(green)
                                        .child(if ready {
                                            "READY TO INSTALL"
                                        } else {
                                            "NEW UPDATE AVAILABLE!"
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_size(px(20.))
                                                .font_weight(FontWeight::BOLD)
                                                .child(format!("v{}", found.version)),
                                        )
                                        .child(
                                            div()
                                                .px_2()
                                                .py(px(2.))
                                                .rounded(px(4.))
                                                .bg(alpha(green, 0.1))
                                                .border_1()
                                                .border_color(alpha(green, 0.2))
                                                .text_size(px(9.))
                                                .font_weight(FontWeight::BLACK)
                                                .text_color(green)
                                                .child("LATEST"),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .id("download-update")
                                .px_5()
                                .py(px(10.))
                                .rounded_lg()
                                .flex()
                                .items_center()
                                .gap_2()
                                .map(|button| match downloading {
                                    Some(_) => button.bg(p.active),
                                    None => button
                                        .cursor_pointer()
                                        .bg(green)
                                        .hover(|style| style.bg(rgb(0x16a34a))),
                                })
                                .text_color(ink)
                                .text_size(px(13.))
                                .font_weight(FontWeight::BOLD)
                                .child(match downloading {
                                    Some(_) => spinner(ink),
                                    None => icon(if ready { "refresh-cw" } else { "download" }, 16., ink)
                                        .into_any_element(),
                                })
                                .child(button_text)
                                .on_click(cx.listener(|this, _, window, cx| match this.about.phase {
                                    Phase::Offered => download(this, window, cx),
                                    Phase::Downloading(_) => {}
                                    Phase::Ready => match update::relaunch() {
                                        Ok(()) => cx.quit(),
                                        Err(error) => report(this, &error, cx),
                                    },
                                })),
                        ),
                )
                .children((!release_notes.is_empty()).then(|| {
                    div()
                        .id("update-notes")
                        .max_h(px(300.))
                        .overflow_y_scroll()
                        .p_6()
                        .bg(alpha(p.primary, 0.4))
                        .text_left()
                        .child(notes(radio, &release_notes))
                }))
                .children(downloading.map(|percent| {
                    div()
                        .p_4()
                        .bg(alpha(p.active, 0.3))
                        .border_t_1()
                        .border_color(alpha(p.border, 0.2))
                        .child(
                            div()
                                .w_full()
                                .h(px(6.))
                                .rounded_full()
                                .overflow_hidden()
                                .bg(alpha(p.primary, 0.5))
                                .child(
                                    div()
                                        .h_full()
                                        .rounded_full()
                                        .w(relative(f32::from(percent) / 100.))
                                        .bg(green),
                                ),
                        )
                }))
        }));

    let history = div()
        .overflow_hidden()
        .rounded(px(24.))
        .bg(alpha(p.secondary, 0.3))
        .border_1()
        .border_color(alpha(p.border, 0.5))
        .child(
            div()
                .id("history-toggle")
                .flex()
                .items_center()
                .justify_between()
                .p_6()
                .cursor_pointer()
                .hover(|style| style.bg(alpha(p.surface, 0.5)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_4()
                        .child(
                            div()
                                .size(px(40.))
                                .rounded_2xl()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(alpha(p.accent, 0.1))
                                .child(icon("file-text", 18., p.accent)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .child(label("updateHistory", "Update History")),
                                )
                                .child(
                                    div()
                                        .mt(px(2.))
                                        .text_size(px(10.))
                                        .font_weight(FontWeight::BLACK)
                                        .text_color(p.subtle)
                                        .child(
                                            label("fetchHistory", "Click to show update history")
                                                .to_uppercase(),
                                        ),
                                ),
                        ),
                )
                .child(
                    svg()
                        .path("icons/chevron-right.svg")
                        .size(px(20.))
                        .text_color(p.subtle)
                        .when(about.history_open, |svg| {
                            svg.with_transformation(Transformation::rotate(radians(
                                std::f32::consts::FRAC_PI_2,
                            )))
                        }),
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.about.history_open = !this.about.history_open;
                    if this.about.history_open {
                        load_history(this, cx);
                    }
                    cx.notify();
                })),
        )
        .children(about.history_open.then(|| {
            div()
                .id("history-list")
                .max_h(px(500.))
                .overflow_y_scroll()
                .p_6()
                .bg(alpha(p.primary, 0.3))
                .border_t_1()
                .border_color(alpha(p.border, 0.4))
                .child(match &about.history {
                    None => div()
                        .py_6()
                        .flex()
                        .justify_center()
                        .items_center()
                        .gap_2()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.subtle)
                        .child(spinner(p.subtle))
                        .child(label("loadingHistory", "Loading history...")),
                    Some(releases) if releases.is_empty() => div()
                        .py_6()
                        .flex()
                        .justify_center()
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.subtle)
                        .child(label("errorHistory", "Failed to load history.")),
                    Some(releases) => div().flex().flex_col().gap_8().children(
                        releases.iter().map(|release| release_entry(radio, release)),
                    ),
                })
        }));

    let credits = [
        (
            "SongRec",
            "Open-source Shazam client and library",
            "GPL-3.0",
            "https://github.com/marin-m/SongRec",
        ),
        (
            "radio-browser.info",
            "Community-driven radio database",
            "GPL-3.0",
            "https://www.radio-browser.info",
        ),
        (
            "GPUI",
            "GPU-accelerated UI framework for Rust",
            "Apache-2.0",
            "https://www.gpui.rs",
        ),
        (
            "Symphonia",
            "Symphonia decoding library",
            "MPL-2.0",
            "https://github.com/pdeljanov/Symphonia",
        ),
        (
            "discord-rich-presence",
            "Discord Rich Presence library for Rust",
            "MIT",
            "https://github.com/vionya/discord-rich-presence",
        ),
    ];

    let developer = div()
        .flex()
        .flex_col()
        .gap_4()
        .child(section_title(radio, "user", label("developer", "Developer")))
        .child(
            div()
                .id("developer")
                .group("developer")
                .flex()
                .items_center()
                .gap_4()
                .px_5()
                .py_4()
                .rounded_2xl()
                .cursor_pointer()
                .bg(alpha(p.secondary, 0.4))
                .border_1()
                .border_color(alpha(p.border, 0.4))
                .hover(|style| style.bg(p.hover))
                .child(
                    div()
                        .size(px(40.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(p.accent, 0.1))
                        .child(icon("github", 18., p.accent)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .group_hover("developer", |style| style.text_color(p.accent))
                                .child("Alperen Çetin"),
                        )
                        .child(
                            div()
                                .mt(px(2.))
                                .text_size(px(11.))
                                .text_color(p.subtle)
                                .child("@xacnio"),
                        ),
                )
                .child(
                    icon("external-link", 14., alpha(p.subtle, 0.4))
                        .group_hover("developer", |style| style.text_color(p.accent)),
                )
                .on_click(cx.listener(|this, _, window, cx| {
                    this.open_browser(Some("https://github.com/xacnio"), window, cx)
                })),
        )
        .child(
            div()
                .id("sponsor")
                .group("sponsor")
                .flex()
                .items_center()
                .gap_4()
                .px_5()
                .py_4()
                .rounded_2xl()
                .cursor_pointer()
                .bg(alpha(PINK, 0.06))
                .border_1()
                .border_color(alpha(PINK, 0.2))
                .hover(|style| style.bg(alpha(PINK, 0.12)))
                .child(
                    div()
                        .size(px(40.))
                        .rounded_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(PINK, 0.12))
                        .child(icon("heart-filled", 18., PINK)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .group_hover("sponsor", |style| style.text_color(PINK))
                                .child(label("sponsor", "Sponsor on GitHub")),
                        )
                        .child(
                            div()
                                .mt(px(2.))
                                .text_size(px(11.))
                                .text_color(p.subtle)
                                .child(label("sponsorDesc", "Support Radiocove's development")),
                        ),
                )
                .child(
                    icon("external-link", 14., alpha(p.subtle, 0.4))
                        .group_hover("sponsor", |style| style.text_color(PINK)),
                )
                .on_click(|_, _, cx| cx.open_url(SPONSOR_URL)),
        );

    div()
        .flex()
        .flex_col()
        .gap_10()
        .child(hero)
        .child(developer)
        .child(history)
        .children((!packaged).then(|| {
            div()
                .flex()
                .flex_col()
                .gap_6()
                .child(section_title(radio, "settings", label("title", "Settings")))
                .child(
                    div()
                        .p_6()
                        .rounded_2xl()
                        .bg(alpha(p.secondary, 0.4))
                        .border_1()
                        .border_color(alpha(p.border, 0.4))
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap_4()
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .child(label("autoUpdate", "Automatic Update")),
                                )
                                .child(
                                    div().text_xs().text_color(p.subtle).child(label(
                                        "autoUpdateDesc",
                                        "Check for new updates in the background",
                                    )),
                                ),
                        )
                        .child(
                            crate::settings::toggle(radio, "auto-update", radio.settings.auto_update)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    let enabled = !this.settings.auto_update;
                                    this.save_settings(|settings| settings.auto_update = enabled);
                                    cx.notify();
                                })),
                        ),
                )
        }))
        .child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .child(section_title(
                    radio,
                    "code",
                    label("credits", "Credits & Open Source"),
                ))
                .child(
                    div()
                        .overflow_hidden()
                        .rounded_2xl()
                        .bg(alpha(p.secondary, 0.4))
                        .border_1()
                        .border_color(alpha(p.border, 0.4))
                        .flex()
                        .flex_col()
                        .children(credits.into_iter().enumerate().map(
                            |(index, (name, description, license, url))| {
                                let group = SharedString::from(format!("credit-{index}"));
                                div()
                                    .id(("credit", index))
                                    .group(group.clone())
                                    .flex()
                                    .items_center()
                                    .gap_4()
                                    .px_5()
                                    .py_4()
                                    .cursor_pointer()
                                    .when(index > 0, |row| {
                                        row.border_t_1().border_color(alpha(p.border, 0.2))
                                    })
                                    .hover(|style| style.bg(p.hover))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .text_sm()
                                                            .font_weight(FontWeight::BOLD)
                                                            .group_hover(group.clone(), |style| {
                                                                style.text_color(p.accent)
                                                            })
                                                            .child(name),
                                                    )
                                                    .child(
                                                        div()
                                                            .px(px(6.))
                                                            .py(px(2.))
                                                            .rounded(px(6.))
                                                            .bg(alpha(p.accent, 0.1))
                                                            .text_size(px(9.))
                                                            .text_color(alpha(p.accent, 0.7))
                                                            .child(license),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .mt(px(2.))
                                                    .truncate()
                                                    .text_size(px(11.))
                                                    .text_color(p.subtle)
                                                    .child(description),
                                            ),
                                    )
                                    .child(
                                        icon("chevron-right", 14., alpha(p.subtle, 0.4))
                                            .group_hover(group, |style| {
                                                style.text_color(p.accent)
                                            }),
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.open_browser(Some(url), window, cx)
                                    }))
                            },
                        )),
                ),
        )
        .child(
            div()
                .pb_2()
                .flex()
                .justify_center()
                .items_center()
                .gap(px(6.))
                .child(icon("heart-filled", 10., alpha(p.subtle, 0.3)))
                .child(
                    div()
                        .text_size(px(9.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(alpha(p.subtle, 0.3))
                        .child("BUILT WITH PASSION"),
                ),
        )
}

#[cfg(test)]
mod tests {
    use super::clean;

    #[test]
    fn keeps_only_the_changes() {
        let body = "### 📦 Download Links\r\n\r\n| a | b |\r\n\r\n### 📝 What's New\r\n- one\r\n- two\r\n\r\n---\r\n*CI*";
        assert_eq!(clean(body), "- one\n- two");
    }

    #[test]
    fn drops_downloads_without_a_changes_heading() {
        let body = "Intro\n\n### 📦 Download Links\n| a |\n### Fixes\n- x\n---\nfooter";
        assert_eq!(clean(body), "Intro\n\n\n### Fixes\n- x");
    }
}
