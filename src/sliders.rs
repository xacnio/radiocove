use gpui::*;
use gpui_component::slider::{SliderEvent, SliderState, SliderValue};
use crate::backend::settings::Settings;

use crate::Radio;

pub struct Sliders {
    pub success: Entity<SliderState>,
    pub fail: Entity<SliderState>,
    _subscriptions: Vec<Subscription>,
}

impl Sliders {
    pub fn new(settings: &Settings, cx: &mut Context<Radio>) -> Self {
        let mut subscriptions = Vec::new();
        let mut make = |min: f32,
                        max: f32,
                        step: f32,
                        value: u32,
                        save: fn(&mut Settings, u32)|
         -> Entity<SliderState> {
            let state = cx.new(|_| {
                SliderState::new()
                    .min(min)
                    .max(max)
                    .step(step)
                    .default_value(value as f32)
            });
            subscriptions.push(cx.subscribe(&state, move |this: &mut Radio, _, event, cx| {
                if let SliderEvent::Change(SliderValue::Single(value)) = event {
                    let value = value.round() as u32;
                    this.save_settings(|settings| save(settings, value));
                    cx.notify();
                }
            }));
            state
        };
        Self {
            success: make(10., 120., 5., settings.auto_identify_cooldown_success, |s, v| {
                s.auto_identify_cooldown_success = v
            }),
            fail: make(5., 60., 5., settings.auto_identify_cooldown_fail, |s, v| {
                s.auto_identify_cooldown_fail = v
            }),
            _subscriptions: subscriptions,
        }
    }

    /// Moves the thumbs to the stored values (after a reset).
    pub fn sync(&self, settings: &Settings, window: &mut Window, cx: &mut Context<Radio>) {
        for (state, value) in [
            (&self.success, settings.auto_identify_cooldown_success),
            (&self.fail, settings.auto_identify_cooldown_fail),
        ] {
            state.update(cx, |slider, cx| slider.set_value(value as f32, window, cx));
        }
    }
}
