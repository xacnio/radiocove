use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use gpui_component::{
    menu::{ContextMenuExt, PopupMenuItem},
    slider::Slider,
};
use crate::backend::player::types::PlaybackStatus;

use crate::{
    desktop, history,
    player_motion::text_entrance,
    settings,
    visuals::{alpha, blend, icon},
    Radio,
};

pub fn render(radio: &Radio, horizontal: bool, window_height: Pixels, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    let station = radio.selected.as_ref();
    let reduced = radio.motion.reduced;
    let tint = radio.motion.current().map(|art| art.tint);
    let size = (!horizontal).then_some(
        (radio.player_panel_width * 0.85)
            .min(f32::from(window_height) * 0.39)
            .clamp(104., 270.),
    );
    let mut root = div()
        .relative()
        .flex()
        .items_center()
        .flex_shrink_0()
        .overflow_hidden()
        .border_color(p.border)
        .when(horizontal, |panel| panel.h(px(100.)).w_full().border_t_1())
        .when(!horizontal, |panel| {
            panel.h_full().w(px(radio.player_panel_width)).border_l_1()
        })
        .bg(p.primary);

    if station.is_some() {
        let light = p.primary.r * 0.299 + p.primary.g * 0.587 + p.primary.b * 0.114 > 0.5;
        root = root.child(radio.motion.backdrop(p.primary, light));
    }

    let Some(station) = station else {
        return root
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .items_center()
                    .gap_3()
                    .child(icon(
                        "radio",
                        if horizontal { 24. } else { 48. },
                        alpha(p.muted, 0.27),
                    ))
                    .children((!horizontal).then(|| {
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(alpha(p.muted, 0.7))
                            .child(radio.label("playing", "selectRadio", "Select a radio"))
                    })),
            )
            .child(layout_button(radio, horizontal, cx));
    };

    let detail = radio.playback_error.as_ref().or(radio.track.as_ref());
    let title = station.name.clone();
    let track_link = radio
        .enriched
        .as_ref()
        .and_then(|item| item["song_link"].as_str())
        .filter(|link| !link.is_empty())
        .map(str::to_owned);

    let status = match radio.status {
        PlaybackStatus::Playing => radio.label("playing", "playing", "Playing"),
        PlaybackStatus::Paused => radio.label("playing", "paused", "Paused"),
        PlaybackStatus::Connecting | PlaybackStatus::Reconnecting => {
            radio.label("playing", "connecting", "Connecting")
        }
        _ => radio.label("playing", "stopped", "Stopped"),
    };

    let content = if let Some(size) = size {
        let compact = f32::from(window_height) < 620.;
        let tags = station
            .tags
            .split(',')
            .map(str::trim)
            .find(|tag| !tag.is_empty());
        let br = radio
            .stream_bitrate
            .as_deref()
            .and_then(|text| text.trim().parse::<u32>().ok())
            .or((station.bitrate > 0).then_some(station.bitrate));
        let accent = p.accent;
        let ring = blend(p.primary, tint.unwrap_or(p.active), 0.48);
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .px_4()
            .pt(px(16.))
            .pb(px(if compact { 12. } else { 36. }))
            .child(
                div()
                    .h(px(24.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .children(tags.map(|tag| pill(tag.to_uppercase(), alpha(accent, 0.15), accent)))
                    .children(
                        br.map(|rate| pill(format!("{rate}K"), alpha(p.primary, 0.45), p.text)),
                    )
                    .children(radio.station_url.clone().map(|url| {
                        radio
                            .icon_button("station-link", "globe", 12., p.muted)
                            .size(px(21.))
                            .rounded_full()
                            .bg(alpha(p.primary, 0.45))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_browser(Some(&url), window, cx)
                            }))
                    })),
            )
            .child(div().h(px(if compact { 10. } else { 18. })))
            .child(
                div()
                    .id("cover")
                    .when(history::has_details(radio), |cover| {
                        cover.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                            history::open_cover(this);
                            cx.notify();
                        }))
                    })
                    .child(radio.motion.disc(radio, size).bg(ring)),
            )
            .child(div().flex_1().min_h(px(6.)))
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .child(text_entrance(
                        div().w_full().h(px(28.)).child(crate::marquee::marquee(
                            "title-line",
                            title.clone().into(),
                            20.,
                            28.,
                            FontWeight::EXTRA_BOLD,
                            p.text,
                            true,
                        )),
                        format!("title-{title}").into(),
                        reduced,
                    ))
                    .children(detail.cloned().map(|text| {
                        text_entrance(
                            div().w_full().h(px(20.)).child(crate::marquee::marquee(
                                "detail-line",
                                text.clone().into(),
                                14.,
                                20.,
                                FontWeight::NORMAL,
                                p.muted,
                                true,
                            )),
                            format!("detail-{text}").into(),
                            reduced,
                        )
                    })),
            )
            .child(div().flex_1().min_h(px(8.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(radio.motion.indicator(radio))
                    .child(
                        div()
                            .text_size(px(10.))
                            .font_weight(FontWeight::BLACK)
                            .child(status.to_uppercase()),
                    ),
            )
            .child(transport(radio, 48., cx).mt(px(7.)))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(15.))
                    .mt_1()
                    .child(
                        radio
                            .icon_button("equalizer", "sliders-horizontal", 18., p.muted)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.show_equalizer = true;
                                cx.notify();
                            })),
                    )
                    .child(identify_button(radio, cx))
                    .child(match track_link {
                        Some(url) => radio
                            .icon_button("track-link", "search", 18., p.muted)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.open_browser(Some(&url), window, cx)
                            }))
                            .into_any_element(),
                        None => div().size(px(28.)).into_any_element(),
                    }),
            )
            .child(volume(radio, 124., cx).mt(px(if compact { 10. } else { 22. })))
    } else {
        div()
            .relative()
            .size_full()
            .flex()
            .items_center()
            .px_6()
            .gap_3()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .id("cover")
                            .when(history::has_details(radio), |cover| {
                                cover.cursor_pointer().on_click(cx.listener(|this, _, _, cx| {
                                    history::open_cover(this);
                                    cx.notify();
                                }))
                            })
                            .child(radio.motion.horizontal_art(radio)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .child(
                                        div().min_w_0().h(px(20.)).child(
                                            crate::marquee::marquee(
                                                "title-line-h",
                                                title.clone().into(),
                                                14.,
                                                20.,
                                                FontWeight::EXTRA_BOLD,
                                                p.text,
                                                false,
                                            )
                                            .fit(),
                                        ),
                                    )
                                    .child(radio.motion.indicator(radio)),
                            )
                            .children(detail.cloned().map(|text| {
                                div().w_full().h(px(16.)).child(crate::marquee::marquee(
                                    "detail-line-h",
                                    text.clone().into(),
                                    12.,
                                    16.,
                                    FontWeight::NORMAL,
                                    p.muted,
                                    false,
                                ))
                            }))
                    ),
            )
            .child(transport(radio, 36., cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(18.))
                    .child(auxiliary(radio, cx, 8.))
                    .child(volume(radio, 84., cx)),
            )
    };

    let stop = radio.label("playing", "stop", "Stop");
    let owner = cx.entity().downgrade();
    root.child(content.context_menu(move |menu, _, _| {
        let stop_owner = owner.clone();
        let mini_owner = owner.clone();
        menu.item(PopupMenuItem::new(stop.clone()).on_click(move |_, _, cx| {
            let _ = stop_owner.update(cx, |radio, cx| radio.stop(cx));
        }))
        .item(PopupMenuItem::new("Mini Player").on_click(move |_, _, cx| {
            let _ = mini_owner.update(cx, |_, cx| desktop::Mini::request(cx));
        }))
    }))
    .child(layout_button(radio, horizontal, cx))
}

fn pill(text: String, background: Rgba, foreground: Rgba) -> Div {
    div()
        .px_2()
        .h(px(20.))
        .rounded(px(5.))
        .flex()
        .items_center()
        .bg(background)
        .text_color(foreground)
        .font_weight(FontWeight::BOLD)
        .text_size(px(10.))
        .child(text)
}

fn layout_button(radio: &Radio, horizontal: bool, cx: &Context<Radio>) -> Stateful<Div> {
    radio
        .icon_button(
            "layout",
            if horizontal {
                "panel-right"
            } else {
                "panel-bottom"
            },
            15.,
            radio.palette.muted,
        )
        .absolute()
        .top_1()
        .right_1()
        .on_click(cx.listener(|this, _, _, cx| {
            this.horizontal = !this.horizontal;
            let horizontal = this.horizontal;
            this.save_settings(|settings| settings.player_horizontal = horizontal);
            cx.notify();
        }))
}

fn transport(radio: &Radio, size: f32, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    let active = matches!(
        radio.status,
        PlaybackStatus::Playing | PlaybackStatus::Connecting | PlaybackStatus::Reconnecting
    );
    div()
        .flex()
        .items_center()
        .gap(px(if size > 36. { 17. } else { 12. }))
        .child(skip_button(radio, "previous", "skip-back-fill", if size > 36. { 28. } else { 20. }).on_click(cx.listener(|this, _, _, cx| this.step(-1, cx))))
        .child(
            div()
                .id("play-pause")
                .size(px(size))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(p.text)
                .cursor_pointer()
                .hover(|style| style.bg(blend(p.text, p.muted, 0.24)))
                .child(icon(
                    if active { "pause" } else { "play" },
                    if size > 36. { 20. } else { 16. },
                    p.primary,
                ))
                .on_click(cx.listener(|this, _, _, cx| this.toggle(cx))),
        )
        .child(skip_button(radio, "next", "skip-forward-fill", if size > 36. { 28. } else { 20. }).on_click(cx.listener(|this, _, _, cx| this.step(1, cx))))
}

fn skip_button(radio: &Radio, id: &'static str, name: &'static str, size: f32) -> Stateful<Div> {
    let (idle, hover) = (radio.palette.subtle, radio.palette.text);
    div()
        .id(id)
        .group(id)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .child(
            svg()
                .path(format!("icons/{name}.svg"))
                .size(px(size))
                .flex_shrink_0()
                .text_color(idle)
                .group_hover(id, move |style| style.text_color(hover)),
        )
}

fn volume(radio: &Radio, width: f32, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .flex_shrink_0()
        .child(
            radio
                .icon_button(
                    "mute",
                    if radio.volume <= 0. {
                        "volume-x"
                    } else {
                        "volume-2"
                    },
                    17.,
                    p.muted,
                )
                .size(px(23.))
                .on_click(cx.listener(|this, _, window, cx| this.toggle_mute(window, cx))),
        )
        .child(
            div()
                .w(px(width))
                .h(px(28.))
                .relative()
                .flex()
                .items_center()
                .cursor_pointer()
                .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, window, cx| {
                    if event.modifiers.control {
                        return;
                    }
                    let up = match event.delta {
                        ScrollDelta::Pixels(delta) => f32::from(delta.y),
                        ScrollDelta::Lines(delta) => delta.y,
                    };
                    if up == 0. {
                        return;
                    }
                    let volume = (this.volume + if up > 0. { 0.05 } else { -0.05 }).clamp(0., 1.);
                    this.volume_slider
                        .update(cx, |slider, cx| slider.set_value(volume, window, cx));
                    this.set_volume(volume, cx);
                    cx.stop_propagation();
                }))
                .child(
                    div()
                        .h(px(4.))
                        .w_full()
                        .rounded_full()
                        .overflow_hidden()
                        .bg(alpha(p.muted, 0.16))
                        .child(
                            div()
                                .h_full()
                                .w(relative(radio.volume))
                                .rounded_full()
                                .bg(p.text),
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
        )
        .child(
            div()
                .w(px(31.))
                .text_right()
                .text_size(px(10.))
                .text_color(p.subtle)
                .child(format!("{:.0}%", radio.volume * 100.)),
        )
}

fn auxiliary(radio: &Radio, cx: &Context<Radio>, gap: f32) -> Div {
    let p = &radio.palette;
    div()
        .flex()
        .items_center()
        .gap(px(gap))
        .child(
            radio
                .icon_button("equalizer", "sliders-horizontal", 18., p.muted)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.show_equalizer = true;
                    cx.notify();
                })),
        )
        .child(identify_button(radio, cx))
}

fn identify_button(radio: &Radio, cx: &Context<Radio>) -> Stateful<Div> {
    let p = &radio.palette;
    {
            radio
                .icon_button(
                    "identify",
                    "shazam",
                    18.,
                    if radio.history.busy || radio.settings.auto_identify {
                        p.accent
                    } else {
                        p.muted
                    },
                )
                .when(
                    radio.status != crate::backend::player::types::PlaybackStatus::Playing
                        && !radio.settings.auto_identify,
                    |button| button.opacity(0.3),
                )
                .relative()
                .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                    this.history.hovered = *hovered;
                    cx.notify();
                }))
                .children(history::ping(radio))
                .children(history::phase_card(radio))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| history::press(this, cx)),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(|this, _, _, cx| history::release(this, cx)),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(|this, _, _, _| this.history.cancel_press()),
                )
    }
}

pub fn equalizer_overlay(radio: &Radio, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    div()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x00000088))
        .child(
            div()
                .relative()
                .w(px(430.))
                .max_w_full()
                .child(settings::equalizer(radio, cx))
                .child(
                    radio
                        .icon_button("close-equalizer", "x", 16., p.muted)
                        .absolute()
                        .top_2()
                        .right_2()
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_equalizer = false;
                            cx.notify();
                        })),
                ),
        )
}
