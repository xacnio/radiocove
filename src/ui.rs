//! UI scale: Windows' text size setting times the user's zoom.

use std::{
    cell::RefCell,
    collections::HashSet,
    sync::atomic::{AtomicU32, Ordering},
    time::{Duration, Instant},
};

use gpui::{EntityId, Window};

static SCALE: AtomicU32 = AtomicU32::new(0x3f80_0000); // 1.0f32

pub const STEPS: [f32; 10] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75];

pub fn px(value: f32) -> gpui::Pixels {
    gpui::px(value * scale())
}

pub fn scale() -> f32 {
    f32::from_bits(SCALE.load(Ordering::Relaxed))
}

pub fn set(scale: f32) {
    SCALE.store(scale.clamp(0.5, 3.).to_bits(), Ordering::Relaxed);
}

/// The Windows text size setting (100% = 1.0).
pub fn system_text_scale() -> f32 {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let output = std::process::Command::new("reg")
            .args([
                "query",
                r"HKCU\SOFTWARE\Microsoft\Accessibility",
                "/v",
                "TextScaleFactor",
            ])
            .creation_flags(0x0800_0000)
            .output();
        if let Ok(output) = output {
            let text = String::from_utf8_lossy(&output.stdout);
            if let Some(value) = text
                .split_whitespace()
                .last()
                .and_then(|word| u32::from_str_radix(word.trim_start_matches("0x"), 16).ok())
            {
                return (value as f32 / 100.).clamp(1., 2.25);
            }
        }
    }
    1.
}

/// Moves one step through the zoom ladder (`direction` > 0 zooms in).
pub fn step(current: f32, direction: i32) -> f32 {
    let index = STEPS
        .iter()
        .position(|step| (*step - current).abs() < 0.01)
        .unwrap_or(5) as i32;
    STEPS[(index + direction).clamp(0, STEPS.len() as i32 - 1) as usize]
}

/// For looping animations: ~70 fps (30 unfocused) instead of every refresh, to save CPU.
pub fn animate(window: &mut Window) {
    thread_local!(static PENDING: RefCell<HashSet<EntityId>> = RefCell::default());
    fn wait(window: &Window, view: EntityId, due: Instant) {
        window.on_next_frame(move |window, cx| {
            if Instant::now() < due {
                wait(window, view, due);
            } else {
                PENDING.with(|pending| pending.borrow_mut().remove(&view));
                cx.notify(view);
            }
        });
    }
    let view = window.current_view();
    if PENDING.with(|pending| pending.borrow_mut().insert(view)) {
        let interval = if window.is_window_active() { 13 } else { 31 };
        wait(window, view, Instant::now() + Duration::from_millis(interval));
    }
}
