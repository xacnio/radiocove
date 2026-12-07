//! Clickable station badges with a "+N" overflow popup.

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use crate::backend::{settings::Settings, stations::Station};

use crate::{filters::Group, visuals::alpha, Radio, View};

#[derive(Clone)]
pub struct Item {
    kind: Group,
    label: String,
    value: String,
    max_width: f32,
}

pub struct Popup {
    items: Vec<Item>,
    position: Point<Pixels>,
}

pub fn items(station: &Station, settings: &Settings) -> Vec<Item> {
    let mut items = Vec::new();
    if !settings.hide_location && !station.country.is_empty() {
        let label = if station.state.is_empty() {
            station.country.clone()
        } else {
            format!("{}, {}", station.country, station.state)
        };
        items.push(Item {
            kind: Group::Locations,
            label,
            value: station.country.to_lowercase(),
            max_width: 200.,
        });
    }
    if !settings.hide_language {
        if let Some(language) = station.language.split(',').next().map(str::trim) {
            if !language.is_empty() {
                items.push(Item {
                    kind: Group::Languages,
                    label: language.to_owned(),
                    value: language.to_lowercase(),
                    max_width: 150.,
                });
            }
        }
    }
    if !settings.hide_tags {
        for tag in station.tags.split(',').map(str::trim).filter(|tag| !tag.is_empty()) {
            items.push(Item {
                kind: Group::Categories,
                label: tag.to_owned(),
                value: tag.to_lowercase(),
                max_width: 160.,
            });
        }
    }
    items
}

/// Estimated widths decide what folds into "+N".
pub fn split(items: Vec<Item>, container: f32) -> (Vec<Item>, Vec<Item>) {
    const BADGE: f32 = 36.;
    const MINIMUM: f32 = 45.;
    let room = (container - 140.).max(150.);
    let mut used = 0.;
    let (mut visible, mut hidden) = (Vec::new(), Vec::new());
    let count = items.len();
    for (index, mut item) in items.clone().into_iter().enumerate() {
        let width = (item.label.chars().count() as f32 * 7. + 24.).min(item.max_width);
        let last = index + 1 == count;
        let reserve = if last { 0. } else { BADGE };
        if used + width + reserve > room {
            let left = (room - used - reserve).max(0.);
            if left >= MINIMUM || index == 0 {
                item.max_width = left.max(MINIMUM);
                visible.push(item);
                if !last {
                    hidden.extend(items[index + 1..].iter().cloned());
                }
            } else {
                hidden.extend(items[index..].iter().cloned());
            }
            break;
        }
        used += width;
        visible.push(item);
    }
    (visible, hidden)
}

fn badge(radio: &Radio, id: SharedString, item: &Item, cx: &Context<Radio>) -> Stateful<Div> {
    let p = &radio.palette;
    let pick = item.clone();
    div()
        .id(id)
        .flex_shrink_0()
        .max_w(px(item.max_width))
        .rounded(px(4.))
        .px_2()
        .h(px(20.))
        .flex()
        .items_center()
        .cursor_pointer()
        .bg(alpha(p.accent, 0.15))
        .hover(|style| style.bg(alpha(p.accent, 0.3)))
        .text_color(p.accent)
        .text_size(px(10.))
        .font_weight(FontWeight::MEDIUM)
        .child(div().truncate().child(item.label.to_uppercase()))
        .on_click(cx.listener(move |this, _, window, cx| {
            cx.stop_propagation();
            this.tag_popup = None;
            this.select_view(View::Library, window, cx);
            this.filter = Some((pick.kind, pick.value.clone(), pick.label.clone()));
            cx.notify();
        }))
}

pub fn render(
    radio: &Radio,
    station: &Station,
    visible: Vec<Item>,
    hidden: Vec<Item>,
    cx: &Context<Radio>,
) -> Div {
    let p = &radio.palette;
    let key = &station.stationuuid;
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .children(visible.iter().enumerate().map(|(index, item)| {
            badge(radio, SharedString::from(format!("badge-{key}-{index}")), item, cx)
        }))
        .children((!hidden.is_empty()).then(|| {
            let count = hidden.len();
            div()
                .id(SharedString::from(format!("more-{key}")))
                .flex_shrink_0()
                .rounded(px(4.))
                .px_2()
                .h(px(20.))
                .flex()
                .items_center()
                .cursor_pointer()
                .opacity(0.7)
                .bg(alpha(p.accent, 0.15))
                .text_color(p.accent)
                .text_size(px(10.))
                .font_weight(FontWeight::MEDIUM)
                .child(format!("+{count}"))
                .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                    cx.stop_propagation();
                    this.tag_popup = Some(Popup {
                        items: hidden.clone(),
                        position: event.position(),
                    });
                    cx.notify();
                }))
        }))
}

pub fn popup(radio: &Radio, cx: &Context<Radio>) -> Option<impl IntoElement> {
    let open = radio.tag_popup.as_ref()?;
    let p = &radio.palette;
    Some(deferred(
        anchored()
            .position(open.position)
            .anchor(Corner::BottomLeft)
            .snap_to_window_with_margin(px(8.))
            .child(
                div()
                    .id("tag-popup")
                    .occlude()
                    .mb_2()
                    .p(px(10.))
                    .max_w(px(220.))
                    .rounded_lg()
                    .bg(p.secondary)
                    .border_1()
                    .border_color(p.border)
                    .shadow_2xl()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .child(
                        div()
                            .w_full()
                            .text_size(px(9.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.subtle)
                            .child("ADDITIONAL TAGS"),
                    )
                    .children(open.items.iter().enumerate().map(|(index, item)| {
                        let mut item = item.clone();
                        item.max_width = 180.;
                        badge(radio, SharedString::from(format!("hidden-{index}")), &item, cx)
                    }))
                    .on_mouse_down_out(cx.listener(|this, _, _, cx| {
                        this.tag_popup = None;
                        cx.notify();
                    })),
            ),
    ))
}
