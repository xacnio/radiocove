use std::time::{Duration, Instant};

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use serde_json::Value;

use crate::{
    artwork,
    visuals::{alpha, icon},
    Radio,
};

const DURATION: f32 = 5.;
const ENTER: f32 = 0.3;
const HIDE: f32 = 0.4;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Shazam,
    Success,
    Error,
    Info,
}

pub struct Toast {
    id: u64,
    kind: Kind,
    title: Option<SharedString>,
    message: SharedString,
    artist: Option<SharedString>,
    cover: Option<String>,
    song: Option<Value>,
    update: bool,
    duration: f32,
    remaining: f32,
    hiding: Option<Instant>,
    born: Instant,
    hovered: bool,
    drawn: bool,
}

impl Toast {
    fn new(kind: Kind, title: Option<SharedString>, message: SharedString) -> Self {
        Self {
            id: 0,
            kind,
            title,
            message,
            artist: None,
            cover: None,
            song: None,
            update: false,
            duration: DURATION,
            remaining: DURATION,
            hiding: None,
            born: Instant::now(),
            hovered: false,
            drawn: false,
        }
    }

    pub fn success(title: SharedString, message: SharedString) -> Self {
        Self::new(Kind::Success, Some(title), message)
    }

    pub fn info(title: SharedString, message: SharedString) -> Self {
        Self::new(Kind::Info, Some(title), message)
    }

    pub fn error(title: SharedString, message: SharedString) -> Self {
        Self::new(Kind::Error, Some(title), message)
    }

    /// Stays longer; clicking it opens the update panel.
    pub fn update(title: SharedString, message: SharedString) -> Self {
        let mut toast = Self::info(title, message);
        toast.update = true;
        toast.duration = 15.;
        toast.remaining = 15.;
        toast
    }

    /// A match found by auto identification; clicking it opens the result.
    pub fn shazam(song: Value) -> Self {
        let text = |key: &str| song[key].as_str().filter(|text| !text.is_empty()).map(str::to_owned);
        let mut toast = Self::new(
            Kind::Shazam,
            text("title").map(Into::into),
            SharedString::default(),
        );
        toast.artist = text("artist").map(Into::into);
        toast.cover = text("cover");
        toast.song = Some(song);
        toast
    }
}

#[derive(Default)]
pub struct Toasts {
    items: Vec<Toast>,
    next: u64,
    ticked: Option<Instant>,
}

impl Toasts {
    pub fn push(&mut self, mut toast: Toast) {
        self.next += 1;
        toast.id = self.next;
        self.drop_missed();
        self.items.push(toast);
    }

    /// Toasts that ran out while the window was hidden are not shown afterwards.
    fn drop_missed(&mut self) {
        self.items.retain(|toast| {
            toast.drawn || toast.update || toast.born.elapsed().as_secs_f32() < toast.duration
        });
    }

    fn close(&mut self, id: u64) {
        if let Some(toast) = self.items.iter_mut().find(|toast| toast.id == id) {
            toast.hiding.get_or_insert_with(Instant::now);
        }
    }

    /// Timers pause while hovered.
    pub fn advance(&mut self, window: &mut Window) {
        let now = Instant::now();
        let dt = self
            .ticked
            .map_or(0., |last| now.saturating_duration_since(last).as_secs_f32());
        self.drop_missed();
        for toast in &mut self.items {
            toast.drawn = true;
            if toast.hiding.is_none() && !toast.hovered {
                toast.remaining -= dt;
                if toast.remaining <= 0. {
                    toast.hiding = Some(now);
                }
            }
        }
        self.items.retain(|toast| {
            toast
                .hiding
                .is_none_or(|since| now.saturating_duration_since(since) < Duration::from_secs_f32(HIDE))
        });
        self.ticked = (!self.items.is_empty()).then_some(now);
        let sliding = self
            .items
            .iter()
            .any(|toast| toast.hiding.is_some() || toast.born.elapsed().as_secs_f32() < ENTER);
        if sliding {
            window.request_animation_frame();
        } else if !self.items.is_empty() {
            crate::ui::animate(window);
        }
    }
}

impl Radio {
    pub fn toast(&mut self, toast: Toast, cx: &mut Context<Self>) {
        self.toasts.push(toast);
        cx.notify();
    }
}

fn ease_out(progress: f32) -> f32 {
    ease_out_quint()(progress.clamp(0., 1.))
}

/// Above the bottom player bar, or left of the side player.
pub fn overlay(radio: &Radio, right: f32, bottom: f32, cx: &Context<Radio>) -> Div {
    div()
        .absolute()
        .right(px(right))
        .bottom(px(bottom))
        .flex()
        .flex_col()
        .items_end()
        .gap_3()
        .children(radio.toasts.items.iter().map(|toast| view(radio, toast, cx)))
}

fn view(radio: &Radio, toast: &Toast, cx: &Context<Radio>) -> Stateful<Div> {
    let p = &radio.palette;
    let id = toast.id;
    let shazam = toast.kind == Kind::Shazam;
    let entering = ease_out(toast.born.elapsed().as_secs_f32() / ENTER);
    let leaving = toast
        .hiding
        .map_or(0., |since| ease_out(since.elapsed().as_secs_f32() / HIDE));
    let visible = entering * (1. - leaving);
    let bar = if toast.kind == Kind::Error { p.danger } else { p.accent };
    let clickable = (toast.song.is_some() || toast.update) && toast.hiding.is_none();

    let visual = if shazam {
        let cover = toast.cover.as_deref().and_then(artwork::image_source);
        div()
            .size(px(40.))
            .rounded_lg()
            .overflow_hidden()
            .flex_shrink_0()
            .border_1()
            .border_color(alpha(p.border, 0.5))
            .child(match cover {
                Some(source) => img(source)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(alpha(p.accent, 0.1))
                    .child(icon("music", 16., p.accent))
                    .into_any_element(),
            })
    } else {
        let (name, color) = match toast.kind {
            Kind::Success => ("circle-check", p.accent),
            Kind::Error => ("circle-alert", p.danger),
            _ => ("info", p.accent),
        };
        div()
            .size(px(36.))
            .rounded_lg()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(p.surface)
            .border_1()
            .border_color(alpha(p.border, 0.5))
            .child(icon(name, 18., color))
    };

    let content = if shazam {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .mb(px(2.))
                    .child(div().size(px(6.)).rounded_full().bg(p.accent))
                    .child(
                        div()
                            .text_size(px(9.))
                            .font_weight(FontWeight::BLACK)
                            .text_color(p.accent)
                            .child(
                                radio
                                    .label("notifications", "autoFound", "Auto Identified")
                                    .to_uppercase(),
                            ),
                    ),
            )
            .children(toast.title.clone().map(|title| {
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .child(title)
            }))
            .children(toast.artist.clone().map(|artist| {
                div()
                    .text_size(px(10.))
                    .line_height(px(14.))
                    .text_color(alpha(p.muted, 0.85))
                    .child(artist)
            }))
    } else {
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .justify_center()
            .children(toast.title.clone().map(|title| {
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::BOLD)
                    .child(title)
            }))
            .child(
                div()
                    .mt(px(2.))
                    .text_size(px(10.))
                    .line_height(px(15.))
                    .text_color(p.subtle)
                    .child(toast.message.clone()),
            )
    };

    div()
        .id(SharedString::from(format!("toast-{id}")))
        .relative()
        .top(px(16. * (1. - visible)))
        .left(px(16. * (1. - entering)))
        .opacity(visible)
        .w(px(if shazam { 260. } else { 280. }))
        .p(px(10.))
        .rounded(px(16.))
        .overflow_hidden()
        .bg(alpha(p.secondary, 0.96))
        .border_1()
        .border_color(if shazam {
            alpha(p.accent, 0.3)
        } else {
            alpha(p.border, 0.5)
        })
        .shadow_lg()
        .when(clickable, |toast| {
            toast
                .cursor_pointer()
                .hover(|style| style.bg(alpha(p.hover, 0.96)))
        })
        .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
            if let Some(toast) = this.toasts.items.iter_mut().find(|toast| toast.id == id) {
                toast.hovered = *hovered;
            }
            cx.notify();
        }))
        .when(toast.update && clickable, |card| {
            card.on_click(cx.listener(move |this, _, _, cx| {
                this.toasts.close(id);
                crate::about::open(this);
                cx.notify();
            }))
        })
        .when_some(toast.song.clone().filter(|_| clickable), |card, song| {
            card.on_click(cx.listener(move |this, _, _, cx| {
                this.toasts.close(id);
                crate::history::show_song(this, song.clone());
                cx.notify();
            }))
        })
        .child(
            div()
                .flex()
                .items_start()
                .gap_3()
                .w_full()
                .child(visual)
                .child(content)
                .child(
                    div()
                        .id(SharedString::from(format!("toast-close-{id}")))
                        .flex_shrink_0()
                        .mt(px(2.))
                        .cursor_pointer()
                        .child(icon("x", 14., p.subtle))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.toasts.close(id);
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .mt(px(9.))
                .mx(px(2.))
                .h(px(3.))
                .rounded_full()
                .overflow_hidden()
                .bg(alpha(bar, 0.14))
                .child(
                    div()
                        .h_full()
                        .rounded_full()
                        .w(relative((toast.remaining / toast.duration).clamp(0., 1.)))
                        .bg(alpha(bar, 0.85)),
                ),
        )
}
