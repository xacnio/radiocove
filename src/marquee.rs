//! Single-line text that scrolls when it does not fit.

use std::time::Instant;

use gpui::*;

use crate::ui;

const DELAY: f32 = 1.5;
const FADE: f32 = 0.6;
const SPEED: f32 = 45.;
const GAP: f32 = 64.;

pub struct Marquee {
    id: ElementId,
    text: SharedString,
    size: f32,
    weight: FontWeight,
    color: Rgba,
    height: f32,
    centered: bool,
    fit: bool,
}

impl Marquee {
    /// Takes only the width the text needs.
    pub fn fit(mut self) -> Self {
        self.fit = true;
        self
    }
}

pub fn marquee(
    id: impl Into<ElementId>,
    text: SharedString,
    size: f32,
    height: f32,
    weight: FontWeight,
    color: Rgba,
    centered: bool,
) -> Marquee {
    Marquee {
        id: id.into(),
        text,
        size,
        weight,
        color,
        height,
        centered,
        fit: false,
    }
}

struct State {
    text: SharedString,
    since: Instant,
}

impl IntoElement for Marquee {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Marquee {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(self.id.clone())
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.height = ui::px(self.height).into();
        style.min_size.width = px(0.).into();
        if !self.fit {
            style.size.width = relative(1.).into();
            return (window.request_layout(style, [], cx), ());
        }
        let text = self.text.clone();
        let size = ui::px(self.size);
        let weight = self.weight;
        let height = ui::px(self.height);
        let layout = window.request_measured_layout(style, move |known, available, window, _| {
            let mut text_style = window.text_style();
            text_style.font_weight = weight;
            let run = text_style.to_run(text.len());
            let line = window.text_system().shape_line(text.clone(), size, &[run], None);
            let room = match available.width {
                AvailableSpace::Definite(width) => width,
                _ => line.width,
            };
            gpui::size(known.width.unwrap_or(line.width.min(room)), height)
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut Window,
        _: &mut App,
    ) {
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        let size = ui::px(self.size);
        let mut style = window.text_style();
        style.font_weight = self.weight;
        style.color = self.color.into();
        let run = style.to_run(self.text.len());
        let line = window
            .text_system()
            .shape_line(self.text.clone(), size, &[run.clone()], None);
        let line_height = ui::px(self.height);
        let width = f32::from(line.width);
        let room = f32::from(bounds.size.width);
        let top = bounds.origin.y + (bounds.size.height - line_height) / 2.;

        let elapsed = window.with_element_state::<State, _>(id.unwrap(), |state, _| {
            let mut state = state.unwrap_or_else(|| State {
                text: self.text.clone(),
                since: Instant::now(),
            });
            if state.text != self.text {
                state.text = self.text.clone();
                state.since = Instant::now();
            }
            let elapsed = state.since.elapsed().as_secs_f32();
            (elapsed, state)
        });

        let overflowing = width > room + 8. * ui::scale();
        if !overflowing {
            let left = if self.centered {
                bounds.origin.x + px((room - width) / 2.)
            } else {
                bounds.origin.x
            };
            let _ = line.paint(point(left, top), line_height, window, cx);
            return;
        }

        ui::animate(window);
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if elapsed < DELAY {
                let _ = line.paint(bounds.origin.clone().apply_y(top), line_height, window, cx);
                return;
            }
            let moving = elapsed - DELAY;
            let cycle = width + GAP * ui::scale();
            let pass = cycle / (SPEED * ui::scale());
            let rest = pass * 0.15;
            let phase = moving % (pass + rest);
            let offset = if phase < rest {
                0.
            } else {
                cycle * ((phase - rest) / pass)
            };
            // The scrolling copy fades in as the static one leaves.
            let mut faded = style.clone();
            faded.color.a = (moving / FADE).min(1.);
            let faded_run = faded.to_run(self.text.len());
            let copy = window
                .text_system()
                .shape_line(self.text.clone(), size, &[faded_run], None);
            for index in 0..2 {
                let left = bounds.origin.x + px(index as f32 * cycle - offset);
                let _ = copy.paint(point(left, top), line_height, window, cx);
            }
        });
    }
}

trait ApplyY {
    fn apply_y(self, y: Pixels) -> Point<Pixels>;
}

impl ApplyY for Point<Pixels> {
    fn apply_y(self, y: Pixels) -> Point<Pixels> {
        point(self.x, y)
    }
}
