//! Right-click "Quick Image": finds a logo on the web for a station and applies it.

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use crate::backend::stations::Station;

use crate::{
    image_search::{self, Found},
    toast::Toast,
    visuals::alpha,
    Radio,
};

pub struct QuickImage {
    station: Station,
    results: Option<Vec<Found>>,
    applying: Option<usize>,
}

/// `auto` applies the first hit without asking.
pub fn start(
    radio: &mut Radio,
    station: Station,
    auto: bool,
    window: &mut Window,
    cx: &mut Context<Radio>,
) {
    if !auto {
        radio.quick_image = Some(QuickImage {
            station: station.clone(),
            results: None,
            applying: None,
        });
    }
    let query = format!("{} logo", station.name);
    let target = station.clone();
    image_search::search(query, window, cx, move |radio, found, cx| {
        if auto {
            match found.first() {
                Some(first) => apply(radio, target, first.url.clone(), cx),
                None => {
                    let message = radio.label("ctx", "quickImageNotFound", "No images found.");
                    radio.toast(Toast::info(SharedString::default(), message), cx);
                }
            }
        } else if let Some(quick) = &mut radio.quick_image {
            if quick.station.stationuuid == target.stationuuid {
                quick.results = Some(found);
            }
        }
        cx.notify();
    });
    cx.notify();
}

fn apply(radio: &mut Radio, station: Station, url: String, cx: &mut Context<Radio>) {
    let task = radio.runtime.spawn(image_search::download(url));
    cx.spawn(async move |this, cx| {
        let result = task.await;
        let _ = this.update(cx, |radio, cx| {
            match result {
                Ok(Ok(path)) => {
                    let id = station.stationuuid.clone();
                    let updated = radio.store.update(|stations| {
                        if let Some(current) = stations.iter_mut().find(|s| s.stationuuid == id) {
                            current.favicon = path.clone();
                        } else {
                            let mut copy = station.clone();
                            copy.favicon = path.clone();
                            crate::backend::library::push(stations, copy);
                        }
                    });
                    match updated {
                        Ok(stations) => {
                            radio.set_library(stations);
                            if let Some(selected) = &mut radio.selected {
                                if selected.stationuuid == id {
                                    selected.favicon = path;
                                }
                            }
                            radio.quick_image = None;
                            let message = radio.label(
                                "ctx",
                                "quickImageSuccess",
                                "Image successfully changed!",
                            );
                            radio.toast(Toast::success(SharedString::default(), message), cx);
                        }
                        Err(error) => {
                            radio.toast(Toast::error(SharedString::default(), error.to_string().into()), cx)
                        }
                    }
                }
                Ok(Err(error)) => {
                    let prefix = radio.label("editStation", "downloadError", "Download error: ");
                    radio.toast(Toast::error(SharedString::default(), format!("{prefix}{error}").into()), cx);
                    if let Some(quick) = &mut radio.quick_image {
                        quick.applying = None;
                    }
                }
                Err(error) => {
                    radio.toast(Toast::error(SharedString::default(), error.to_string().into()), cx)
                }
            }
            cx.notify();
        });
    })
    .detach();
}

pub fn view(radio: &Radio, cx: &Context<Radio>) -> Option<Stateful<Div>> {
    let quick = radio.quick_image.as_ref()?;
    let p = &radio.palette;
    let label = |key, fallback| radio.label("ctx", key, fallback);
    let body = match &quick.results {
        None => div()
            .py_2()
            .text_center()
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(p.subtle)
            .child(label("quickImageSearching", "The wizard is gathering images..."))
            .into_any_element(),
        Some(results) if results.is_empty() => div()
            .py_2()
            .text_center()
            .text_size(px(12.))
            .text_color(p.subtle)
            .child(label("quickImageNotFound", "No images found."))
            .into_any_element(),
        Some(results) => div()
            .id("quick-results")
            .max_h(px(430.))
            .overflow_y_scroll()
            .p_1()
            .flex()
            .flex_wrap()
            .gap_2()
            .children(results.iter().enumerate().map(|(index, found)| {
                let station = quick.station.clone();
                let url = found.url.clone();
                div()
                    .id(("quick", index))
                    .relative()
                    .w(px(142.))
                    .h(px(130.))
                    .rounded_md()
                    .overflow_hidden()
                    .cursor_pointer()
                    .bg(rgba(0x00000033))
                    .border_1()
                    .border_color(transparent_black())
                    .hover(|style| style.border_color(p.accent))
                    .child(
                        img(found.image.clone())
                            .size_full()
                            .object_fit(ObjectFit::Cover),
                    )
                    .children((quick.applying == Some(index)).then(|| {
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgba(0x00000099))
                            .text_size(px(12.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(0xffffff))
                            .child(label("quickImageDownloading", "Downloading"))
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(quick) = &mut this.quick_image {
                            if quick.applying.is_some() {
                                return;
                            }
                            quick.applying = Some(index);
                        }
                        apply(this, station.clone(), url.clone(), cx);
                        cx.notify();
                    }))
            }))
            .into_any_element(),
    };
    Some(
        div()
            .id("quick-image-backdrop")
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000066))
            .on_click(cx.listener(|this, _, _, cx| {
                this.quick_image = None;
                cx.notify();
            }))
            .child(
                div()
                    .id("quick-image-card")
                    .w(px(480.))
                    .max_w_full()
                    .p_4()
                    .rounded_xl()
                    .bg(p.surface)
                    .border_1()
                    .border_color(alpha(p.border, 0.8))
                    .shadow_xl()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .truncate()
                            .text_size(px(14.))
                            .font_weight(FontWeight::BOLD)
                            .child(quick.station.name.clone()),
                    )
                    .child(body),
            ),
    )
}
