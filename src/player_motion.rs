use std::{
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use crate::backend::player::{decoder::AUDIO_LEVEL, types::PlaybackStatus};

use crate::{artwork::PlayerImage, visuals::alpha, Radio};

const DISC_INTRO: f32 = 1.1;
const ARTWORK_FADE: f32 = 0.8;

struct Layer {
    art: PlayerImage,
    born: Instant,
    disc: Option<Arc<RenderImage>>,
    hub: Option<Arc<RenderImage>>,
}

pub struct PlayerMotion {
    pub reduced: bool,
    layers: Vec<Layer>,
    retired: Vec<PlayerImage>,
    retired_frames: Vec<Arc<RenderImage>>,
    disc_side: Arc<AtomicU32>,
    hub_side: Arc<AtomicU32>,
    requested: Option<(String, bool)>,
    new_station: bool,
    cancel: Arc<AtomicBool>,
    changed_at: Instant,
    updated_at: Instant,
    spin: f32,
    playing: bool,
    bars: [f32; 5],
}

impl Default for PlayerMotion {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            reduced: reduced_motion(),
            layers: Vec::new(),
            retired: Vec::new(),
            retired_frames: Vec::new(),
            disc_side: Arc::new(AtomicU32::new(0)),
            hub_side: Arc::new(AtomicU32::new(0)),
            requested: None,
            new_station: false,
            cancel: Arc::new(AtomicBool::new(false)),
            changed_at: now,
            updated_at: now,
            spin: 0.,
            playing: false,
            bars: [0.; 5],
        }
    }
}

impl PlayerMotion {
    pub fn current(&self) -> Option<&PlayerImage> {
        self.layers.last().map(|layer| &layer.art)
    }

    fn previous(&self) -> Option<&PlayerImage> {
        self.layers
            .len()
            .checked_sub(2)
            .map(|index| &self.layers[index].art)
    }

    pub fn request(
        &mut self,
        source: &str,
        is_cover: bool,
        station_changed: bool,
    ) -> Option<Arc<AtomicBool>> {
        if self.requested.as_ref().is_some_and(|(pending, cover)| {
            pending == source && *cover == is_cover
        }) {
            return None;
        }
        self.requested = Some((source.to_owned(), is_cover));
        self.new_station |= station_changed;
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        Some(self.cancel.clone())
    }

    /// The new image fades in over the old ones, so a change mid-fade never jumps.
    pub fn show(&mut self, result: Option<PlayerImage>, request: &Arc<AtomicBool>) {
        if !Arc::ptr_eq(&self.cancel, request) {
            return;
        }
        // A new cover or station replays the disc entrance.
        let new_station = std::mem::take(&mut self.new_station);
        if new_station || result.as_ref().is_some_and(|art| art.is_cover) {
            self.changed_at = Instant::now();
            self.spin = 0.;
        }
        match result {
            Some(art) => {
                self.layers.push(Layer { art, born: Instant::now(), disc: None, hub: None });
                while self.layers.len() > 3 {
                    let oldest = self.layers.remove(0);
                    self.retire(oldest);
                }
            }
            None => {
                for layer in std::mem::take(&mut self.layers) {
                    self.retire(layer);
                }
            }
        }
    }

    /// Frees replaced artwork; also needed while hidden, when nothing is drawn.
    pub fn release(&mut self, mut window: Option<&mut Window>, cx: &mut App) {
        for frame in self.retired_frames.drain(..) {
            cx.drop_image(frame, window.as_deref_mut());
        }
        for image in self.retired.drain(..) {
            for part in [image.backdrop, image.picture, image.tile].into_iter().chain(image.hub) {
                cx.drop_image(part, window.as_deref_mut());
            }
        }
    }

    fn retire(&mut self, layer: Layer) {
        self.retired.push(layer.art);
        self.retired_frames.extend(layer.disc.into_iter().chain(layer.hub));
    }

    fn top_fade(&self) -> f32 {
        match self.layers.last() {
            Some(layer) if !self.reduced => ease_out(layer.born.elapsed().as_secs_f32() / ARTWORK_FADE),
            _ => 1.,
        }
    }

    pub fn advance(
        &mut self,
        status: PlaybackStatus,
        volume: f32,
        identifying: bool,
        has_station: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let now = Instant::now();
        let elapsed = self.elapsed();
        let dt = now.saturating_duration_since(self.updated_at).as_secs_f32();
        let playing = status == PlaybackStatus::Playing;
        if playing && self.playing && elapsed > DISC_INTRO {
            self.spin = (self.spin + dt.min(0.1) / 12.).fract();
        }
        self.playing = playing;
        self.updated_at = now;

        let target = if playing && volume > 0. && !self.reduced {
            (f32::from_bits(AUDIO_LEVEL.load(Ordering::Relaxed)) * 1.4).max(0.02)
        } else {
            0.
        };
        let smoothing = 1. - (-dt * 17.).exp();
        for (index, bar) in self.bars.iter_mut().enumerate() {
            // Each bar sways at its own pace, the middle one reaching highest.
            let phase = elapsed * [9.2, 12.7, 10.9, 13.8, 8.4][index] + index as f32 * 1.7;
            let factor = [0.55, 0.9, 1.25, 0.95, 0.6][index] * (1. + phase.sin() * 0.3);
            *bar += ((target * factor).min(1.) - *bar) * smoothing;
        }
        if let Some(settled) = self
            .layers
            .iter()
            .rposition(|layer| self.reduced || layer.born.elapsed().as_secs_f32() >= ARTWORK_FADE)
        {
            for layer in self.layers.drain(..settled).collect::<Vec<_>>() {
                self.retire(layer);
            }
        }

        let progress = if self.reduced { 1. } else { ease_out(elapsed / DISC_INTRO) };
        let (_, _, entrance, _) = disc_entrance(progress);
        let spin = self.spin * 360.;
        if let Some(layer) = self.layers.last_mut().filter(|layer| layer.art.is_cover) {
            if let Some(spinner) = &layer.art.disc_spinner {
                spinner.request(spin + entrance, self.disc_side.load(Ordering::Relaxed));
                if let Some(frame) = spinner.take() {
                    self.retired_frames.extend(layer.disc.replace(frame));
                }
            }
            if let Some(spinner) = &layer.art.hub_spinner {
                spinner.request(spin - 720. * (1. - progress), self.hub_side.load(Ordering::Relaxed));
                if let Some(frame) = spinner.take() {
                    self.retired_frames.extend(layer.hub.replace(frame));
                }
            }
        }
        self.release(Some(window), cx);

        // Spinner frames arrive late, so draw a little past the entrance.
        let transitioning = (elapsed < DISC_INTRO + 0.3 && !self.layers.is_empty())
            || self.top_fade() < 1.;
        let connecting = matches!(status, PlaybackStatus::Connecting | PlaybackStatus::Reconnecting);
        if !self.reduced && has_station {
            if transitioning {
                window.request_animation_frame();
            } else if playing
                || identifying
                || connecting
                || self.bars.iter().any(|bar| *bar > 0.01)
            {
                crate::ui::animate(window);
            }
        }
    }

    fn elapsed(&self) -> f32 {
        self.changed_at.elapsed().as_secs_f32()
    }

    pub fn backdrop(&self, primary: Rgba, light: bool) -> Div {
        let fade = self.top_fade();
        let top = self.layers.len().saturating_sub(1);
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .children(self.layers.iter().enumerate().map(|(index, layer)| {
                backdrop_layer(&layer.art, if index == top { fade } else { 1. }, light)
            }))
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(alpha(primary, if light { 0.02 } else { 0.05 }), 0.),
                linear_color_stop(primary, 1.),
            )))
    }

    pub fn horizontal_art(&self, radio: &Radio) -> Div {
        // Old art fades out zooming to 110%, new art fades in from 80%.
        let progress = |born: Instant| {
            if self.reduced {
                1.
            } else {
                ease_out(born.elapsed().as_secs_f32() / ARTWORK_FADE)
            }
        };
        div()
            .relative()
            .size(px(64.))
            .rounded_lg()
            .flex_shrink_0()
            .overflow_hidden()
            .bg(radio.palette.active)
            .when(self.layers.is_empty(), |slot| {
                slot.child(radio.artwork(radio.selected.as_ref(), 64., false))
            })
            .children(self.layers.iter().enumerate().map(|(index, layer)| {
                let entering = progress(layer.born);
                let leaving = self.layers.get(index + 1).map_or(0., |next| progress(next.born));
                tile_sprite(
                    layer.art.tile.clone(),
                    (leaving * 10.).round() as usize,
                    0.8 + 0.2 * entering,
                )
                .absolute()
                .inset_0()
                .opacity(entering.min(1. - leaving))
            }))
    }

    pub fn disc(&self, radio: &Radio, size: f32) -> Div {
        let top = self.current();
        let previous = self.previous();
        let cover = top.filter(|art| art.is_cover);
        let fade = self.top_fade();
        let progress = if self.reduced { 1. } else { ease_out(self.elapsed() / DISC_INTRO) };
        let (scale, y, _, opacity) = disc_entrance(progress);
        let layer = self.layers.last();
        let hub_size = if cover.is_some() { 0.75 - 0.55 * progress.min(fade) } else { 0.75 };

        div()
            .size(px(size))
            .relative()
            .flex_shrink_0()
            .rounded_full()
            .overflow_hidden()
            .shadow_lg()
            .children(previous.filter(|art| art.is_cover).map(|art| {
                disc_layer(size * 0.84)
                    .opacity((1. - progress.min(fade)) * 0.4)
                    .child(sprite(art.picture.clone(), 0, 0.98, 0., true).size_full())
            }))
            .children(cover.map(|art| {
                disc_layer(size * 0.84)
                    .opacity(opacity)
                    .child(measured_sprite(
                        layer.and_then(|layer| layer.disc.clone()).unwrap_or_else(|| art.picture.clone()),
                        scale,
                        y,
                        self.disc_side.clone(),
                        1.,
                    ))
            }))
            .child(
                disc_layer(size * hub_size)
                    .when(cover.is_some(), |hub| hub.bg(radio.palette.primary).rounded_full())
                    .child(if let Some(hub) = cover.and_then(|art| {
                        layer.and_then(|layer| layer.hub.clone()).or_else(|| art.hub.clone())
                    }) {
                        measured_sprite(hub, 1., 0., self.hub_side.clone(), 0.2 / hub_size).into_any_element()
                    } else if let Some(art) = top.filter(|art| !art.is_cover) {
                        div()
                            .relative()
                            .size_full()
                            .children(previous.filter(|old| !old.is_cover).map(|old| {
                                sprite(old.picture.clone(), 0, 1., 0., true)
                                    .absolute()
                                    .inset_0()
                            }))
                            .child(
                                sprite(art.picture.clone(), 0, 0.94 + 0.06 * fade, 0., true)
                                    .absolute()
                                    .inset_0()
                                    .opacity(fade),
                            )
                            .into_any_element()
                    } else {
                        radio.artwork(radio.selected.as_ref(), size * hub_size, true).into_any_element()
                    }),
            )
    }

    pub fn indicator(&self, radio: &Radio) -> AnyElement {
        let p = &radio.palette;
        let connecting = matches!(
            radio.status,
            PlaybackStatus::Connecting | PlaybackStatus::Reconnecting
        );
        // Waveform bars; a travelling crest while connecting.
        let color = if self.playing || connecting { p.accent } else { p.subtle };
        div()
            .flex()
            .items_center()
            .h(px(14.))
            .gap(px(2.))
            .children(self.bars.iter().enumerate().map(|(index, &bar)| {
                let (level, opacity) = if !connecting {
                    (bar, 1.)
                } else if self.reduced {
                    (0.25, 1.)
                } else {
                    let crest = (self.elapsed() * 6.5 - index as f32 * 0.75).sin().max(0.);
                    (0.7 * crest * crest, 0.4 + 0.6 * crest)
                };
                div()
                    .w(px(2.))
                    .h(px(2. + 12. * level))
                    .rounded_full()
                    .bg(color)
                    .opacity(opacity)
            }))
            .into_any_element()
    }
}

fn disc_layer(size: f32) -> Div {
    div()
        .absolute()
        .top(relative(0.5))
        .left(relative(0.5))
        .mt(px(-size / 2.))
        .ml(px(-size / 2.))
        .size(px(size))
}

/// Dark themes darken the average colour, light themes wash it out.
fn ambient(color: Rgba, light: bool) -> Rgba {
    let [r, g, b] = [color.r, color.g, color.b];
    let brightness = (r * 299. + g * 587. + b * 114.) / 1000.;
    let (mix, alpha) = if light {
        if brightness < 40. / 255. {
            (0.85, 0.55)
        } else if brightness < 120. / 255. {
            (0.65, 0.5)
        } else {
            (0.4, 0.45)
        }
    } else if brightness > 220. / 255. {
        (0.1, 0.92)
    } else if brightness > 128. / 255. {
        (0.22, 0.88)
    } else {
        (0.55, 0.82)
    };
    let channel = |value: f32| {
        if light {
            value + (1. - value) * mix
        } else {
            value * mix
        }
    };
    Rgba { r: channel(r), g: channel(g), b: channel(b), a: alpha }
}

fn backdrop_layer(art: &PlayerImage, opacity: f32, light: bool) -> Div {
    div()
        .absolute()
        .inset_0()
        .opacity(opacity)
        .child(img(art.backdrop.clone()).size_full().object_fit(ObjectFit::Cover).opacity(0.4))
        .child(div().absolute().inset_0().bg(ambient(art.tint, light)))
}

fn tile_sprite(image: Arc<RenderImage>, index: usize, scale: f32) -> Div {
    div().size_full().child(
        canvas(|_, _, _| (), move |bounds, _, window, _| {
            let size = size(bounds.size.width * scale, bounds.size.height * scale);
            let center = bounds.center();
            let origin = point(center.x - size.width / 2., center.y - size.height / 2.);
            let _ = window.paint_image(
                Bounds::new(origin, size),
                Corners::all(px(8.) * scale),
                image,
                index,
                false,
            );
        })
        .size_full(),
    )
}

/// `opacity` is ignored on a bare `canvas`, hence the wrapping `div`.
fn sprite(
    image: Arc<RenderImage>,
    index: usize,
    scale: f32,
    y: f32,
    round: bool,
) -> Div {
    div().size_full().child(
        canvas(|_, _, _| (), move |bounds, _, window, _| {
            let size = size(bounds.size.width * scale, bounds.size.height * scale);
            let center = bounds.center();
            let origin = point(center.x - size.width / 2., center.y - size.height / 2. - px(y));
            let radii = Corners::all(if round { size.width / 2. } else { px(8.) * scale });
            let _ = window.paint_image(Bounds::new(origin, size), radii, image, index, false);
        })
        .size_full(),
    )
}

/// Reports the shown pixel width, so the spinner renders at exactly that size.
fn measured_sprite(
    image: Arc<RenderImage>,
    scale: f32,
    y: f32,
    side: Arc<AtomicU32>,
    factor: f32,
) -> Div {
    div().size_full().child(
        canvas(|_, _, _| (), move |bounds, _, window, _| {
            let pixels = f32::from(bounds.size.width) * window.scale_factor() * factor;
            side.store(pixels.round().max(1.) as u32, Ordering::Relaxed);
            let size = size(bounds.size.width * scale, bounds.size.height * scale);
            let center = bounds.center();
            let origin = point(center.x - size.width / 2., center.y - size.height / 2. - px(y));
            let _ = window.paint_image(
                Bounds::new(origin, size),
                Corners::all(size.width / 2.),
                image,
                0,
                false,
            );
        })
        .size_full(),
    )
}

fn disc_entrance(progress: f32) -> (f32, f32, f32, f32) {
    if progress < 0.7 {
        let t = progress / 0.7;
        let scale = 0.4 + 0.65 * t;
        (scale, -120. * (1. - t) * scale, -1080. + 1095. * t, t)
    } else {
        let t = (1. - progress) / 0.3;
        (1. + 0.05 * t, 0., 15. * t, 1.)
    }
}

fn ease_out(progress: f32) -> f32 {
    ease_out_quint()(progress.clamp(0., 1.))
}

pub fn text_entrance(
    element: Div,
    key: SharedString,
    reduced: bool,
) -> AnyElement {
    if reduced {
        return element.into_any_element();
    }
    element
        .with_animation(
            key,
            Animation::new(Duration::from_millis(600)).with_easing(ease_out_quint()),
            |text, progress| text.opacity(progress).relative().top(px(4. * (1. - progress))),
        )
        .into_any_element()
}

fn reduced_motion() -> bool {
    false
}
