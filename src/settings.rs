use std::{rc::Rc, time::{Duration, Instant}};

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use gpui_component::{
    button::{Button, ButtonVariants},
    slider::{Slider, SliderState},
};
use crate::backend::{player::eq, settings::Settings};

use crate::{
    shared,
    visuals::{alpha, blend, icon},
    Radio,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    General,
    Backup,
    Advanced,
    About,
}

pub fn render(radio: &Radio, cx: &Context<Radio>) -> impl IntoElement {
    let p = &radio.palette;
    let label = |key, fallback| radio.label("settings", key, fallback);
    let tabs = [
        (
            Page::General,
            "general",
            "type",
            label("tabGeneral", "General"),
        ),
        (
            Page::Backup,
            "backup",
            "rotate-cw",
            label("tabReset", "Reset & Backup"),
        ),
        (
            Page::Advanced,
            "advanced",
            "zap",
            label("tabAdvanced", "Advanced"),
        ),
        (Page::About, "about", "info", label("tabAbout", "About")),
    ];
    let page = match radio.settings_page {
        Page::General => general(radio, cx).into_any_element(),
        Page::Backup => backup(radio, cx).into_any_element(),
        Page::Advanced => advanced(radio).into_any_element(),
        Page::About => crate::about::render(radio, cx).into_any_element(),
    };

    div()
        .flex_1()
        .min_w_0()
        .min_h_0()
        .h_full()
        .flex()
        .flex_col()
        .bg(p.primary)
        .child(
            div()
                .h(px(64.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_3()
                .px_8()
                .border_b_1()
                .border_color(alpha(p.border, 0.65))
                .child(
                    div()
                        .size(px(28.))
                        .rounded_lg()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(alpha(p.accent, 0.12))
                        .child(icon("settings", 16., p.accent)),
                )
                .child(
                    div()
                        .font_weight(FontWeight::EXTRA_BOLD)
                        .text_sm()
                        .child(label("title", "Settings").to_uppercase()),
                ),
        )
        .child(
            div()
                .h(px(63.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap_3()
                .px_8()
                .border_b_1()
                .border_color(alpha(p.border, 0.65))
                .children(tabs.into_iter().map(|(page, id, symbol, caption)| {
                    let active = radio.settings_page == page;
                    let color = if active { p.accent } else { p.subtle };
                    div()
                        .id(id)
                        .h(px(38.))
                        .px_4()
                        .gap_2()
                        .flex()
                        .items_center()
                        .border_b_2()
                        .border_color(if active { p.accent } else { rgba(0x00000000) })
                        .cursor_pointer()
                        .text_color(color)
                        .text_xs()
                        .font_weight(FontWeight::BOLD)
                        .hover(|style| style.bg(alpha(p.hover, 0.5)))
                        .child(icon(symbol, 14., color))
                        .child(caption)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.settings_page = page;
                            cx.notify();
                        }))
                })),
        )
        .child(
            div()
                .id("settings-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(
                    div().w_full().min_w_0().flex().justify_center().px_8().py_8().child(
                        div()
                            .w_full()
                            .min_w_0()
                            .max_w(px(620.))
                            .flex()
                            .flex_col()
                            .gap_5()
                            .children(radio.settings_error.as_ref().map(|error| {
                                div().text_xs().text_color(p.danger).child(error.clone())
                            }))
                            .child(page),
                    ),
                ),
        )
}

fn general(radio: &Radio, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    let label = |key, fallback| radio.label("settings", key, fallback);
    let languages = [
        ("en", "English"),
        ("tr", "T\u{00fc}rk\u{00e7}e"),
        ("de", "Deutsch"),
    ];
    let current_language = radio.settings.language.as_deref().unwrap_or("en");
    let language_menu = select(
        radio,
        cx,
        "language",
        languages
            .iter()
            .find(|(id, _)| *id == current_language)
            .map_or("English", |(_, name)| *name)
            .into(),
        142.,
        languages
            .into_iter()
            .map(|(id, name)| {
                let action: SelectAction = Rc::new(move |radio, window, cx| {
                    radio.save_settings(|settings| settings.language = Some(id.into()));
                    radio.translations = shared::translations(radio.settings.language.as_deref());
                    let hint = radio.label("sidebar", "searchRadio", "Search radio...");
                    radio
                        .search
                        .update(cx, |input, cx| input.set_placeholder(hint, window, cx));
                });
                (name.into(), id == current_language, action)
            })
            .collect(),
    );
    let default_device = label("defaultDevice", "Default Device");
    let devices = [None]
        .into_iter()
        .chain(radio.audio_devices.iter().cloned().map(Some))
        .map(|device| {
            (
                device
                    .as_ref()
                    .map_or_else(|| default_device.clone(), |name| name.clone().into()),
                device,
            )
        })
        .collect::<Vec<_>>();
    let current_device = radio
        .settings
        .output_device
        .clone()
        .map_or(default_device, Into::into);
    let selected_device = radio.settings.output_device.clone();
    let output_menu = select(
        radio,
        cx,
        "output-device",
        current_device,
        250.,
        devices
            .into_iter()
            .map(|(name, device)| {
                let selected = device == selected_device;
                let action: SelectAction = Rc::new(move |radio, _, cx| {
                    radio.save_settings(|settings| settings.output_device = device.clone());
                    if radio.settings_error.is_none() {
                        radio.restart_playback(cx);
                    }
                });
                (name, selected, action)
            })
            .collect(),
    );
    let theme = radio.settings.theme.as_deref().unwrap_or("system");
    let themes = [
        ("system", "monitor", label("themeSystemShort", "System")),
        ("dark", "moon", label("themeDark", "Dark theme")),
        ("light", "sun", label("themeLight", "Light theme")),
    ];
    let accents = [
        ("green", "Green", 0x1db954),
        ("blue", "Blue", 0x3b82f6),
        ("purple", "Purple", 0xa855f7),
        ("yellow", "Yellow", 0xeab308),
        ("orange", "Orange", 0xf97316),
        ("red", "Red", 0xef4444),
        ("pink", "Pink", 0xec4899),
        ("sky", "Sky", 0x0ea5e9),
        ("indigo", "Indigo", 0x6366f1),
        ("teal", "Teal", 0x14b8a6),
        ("slate", "Slate", 0x64748b),
    ];
    div()
        .flex()
        .flex_col()
        .gap_6()
        .child(heading(
            radio,
            label("app", "App"),
            label("adjustAppExperience", "Adjust your application experience"),
        ))
        .child(
            div()
                .bg(blend(p.primary, p.secondary, 0.55))
                .rounded(px(16.))
                .border_1()
                .border_color(alpha(p.border, 0.75))
                .px_6()
                .child(setting_line(
                    radio,
                    row(
                        radio,
                        label("language", "Language"),
                        label("languageDesc", "Choose your preferred interface language"),
                    ),
                    language_menu,
                ))
                .child(setting_line(
                    radio,
                    row(
                        radio,
                        label("outputDevice", "Audio Output Device"),
                        label("outputDeviceDesc", "Select the output device"),
                    ),
                    output_menu,
                ))
                .child(
                    div()
                        .py_5()
                        .border_b_1()
                        .border_color(alpha(p.border, 0.5))
                        .child(row(
                            radio,
                            label("theme", "Theme"),
                            label("themeDesc", "Choose the application's color theme"),
                        ))
                        .child(div().flex().gap_2().mt_4().children(themes.into_iter().map(
                            |(id, symbol, caption)| {
                                let selected = theme == id;
                                let color = if selected { p.accent } else { p.subtle };
                                div()
                                    .id(id)
                                    .flex_1()
                                    .h(px(67.))
                                    .flex()
                                    .flex_col()
                                    .gap_2()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(11.))
                                    .border_1()
                                    .border_color(if selected { p.accent } else { p.border })
                                    .cursor_pointer()
                                    .hover(|style| style.bg(p.hover))
                                    .bg(if selected {
                                        blend(p.primary, p.accent, 0.13)
                                    } else {
                                        p.surface
                                    })
                                    .child(icon(symbol, 17., color))
                                    .child(
                                        div()
                                            .text_size(px(9.))
                                            .font_weight(FontWeight::BOLD)
                                            .text_color(color)
                                            .child(caption.to_uppercase()),
                                    )
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.save_settings(|settings| {
                                            settings.theme = Some(id.into())
                                        });
                                        apply_palette(this, window, cx);
                                        cx.notify();
                                    }))
                            },
                        ))),
                )
                .child(
                    div()
                        .pt_4()
                        .pb_6()
                        .border_b_1()
                        .border_color(alpha(p.border, 0.5))
                        .child(row(
                            radio,
                            label("accentColor", "Accent Color"),
                            label("accentColorDesc", "Customize the highlight color"),
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(10.))
                                .mt_5()
                                .children(accents.into_iter().map(|(id, name, color)| {
                                    let selected =
                                        radio.settings.accent_color.as_deref().unwrap_or("green")
                                            == id;
                                    Button::new(id)
                                        .ghost()
                                        .cursor_pointer()
                                        .size(px(34.))
                                        .rounded_full()
                                        .p_1()
                                        .border_2()
                                        .border_color(if selected {
                                            p.text
                                        } else {
                                            rgba(0x00000000)
                                        })
                                        .tooltip(name)
                                        .child(
                                            div()
                                                .size(px(24.))
                                                .rounded_full()
                                                .bg(if selected {
                                                    rgb(color)
                                                } else {
                                                    blend(p.surface, rgb(color), 0.70)
                                                })
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .children(
                                                    selected
                                                        .then(|| icon("check", 15., rgb(0xffffff))),
                                                ),
                                        )
                                        .on_click(cx.listener(move |this, _, window, cx| {
                                            this.save_settings(|settings| {
                                                settings.accent_color = Some(id.into())
                                            });
                                            apply_palette(this, window, cx);
                                            cx.notify();
                                        }))
                                })),
                        ),
                )
                .child(switch_row(
                    radio,
                    cx,
                    "mix-accent",
                    label("mixAccent", "Accent Mixing (Tint)"),
                    label(
                        "mixAccentDesc",
                        "Tint background surfaces with the accent color",
                    ),
                    radio.settings.mix_accent,
                    |settings, value| settings.mix_accent = value,
                ))
                .children(cfg!(any(windows, target_os = "macos", target_os = "linux")).then(|| {
                    div()
                        .flex()
                        .flex_col()
                        .child(switch_row(
                            radio,
                            cx,
                            "minimize-to-tray",
                            label("minimizeToTray", "Minimize to tray"),
                            label("minimizeToTrayDesc", "Hide the window to the tray"),
                            radio.settings.minimize_to_tray,
                            |settings, value| settings.minimize_to_tray = value,
                        ))
                        .child(switch_row(
                            radio,
                            cx,
                            "close-to-tray",
                            label("closeToTray", "Close to tray"),
                            label("closeToTrayDesc", "Hide the window to the tray"),
                            radio.settings.close_to_tray,
                            |settings, value| settings.close_to_tray = value,
                        ))
                }))
                .child(switch_row(
                    radio,
                    cx,
                    "skip-ads",
                    label("skipAds", "Skip HLS Ads"),
                    label(
                        "skipAdsDesc",
                        "Automatically skip ad segments in HLS streams",
                    ),
                    radio.settings.skip_ads,
                    |settings, value| settings.skip_ads = value,
                ))
                .child(switch_row(
                    radio,
                    cx,
                    "discord",
                    label("discordRpc", "Discord Rich Presence"),
                    label(
                        "discordRpcDesc",
                        "Show what you are listening to on Discord",
                    ),
                    radio.settings.discord_rpc,
                    |settings, value| settings.discord_rpc = value,
                )),
        )
}

fn slider_card(
    radio: &Radio,
    title: SharedString,
    state: &Entity<SliderState>,
    value: u32,
    tint: Rgba,
    ends: [SharedString; 3],
) -> Div {
    let p = &radio.palette;
    div()
        .flex_1()
        .min_w(px(200.))
        .p_4()
        .rounded_xl()
        .bg(alpha(p.secondary, 0.4))
        .border_1()
        .border_color(alpha(p.border, 0.4))
        .flex()
        .flex_col()
        .gap_3()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .text_size(px(10.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(p.subtle)
                        .child(title.to_uppercase()),
                )
                .child(
                    div()
                        .px_2()
                        .py(px(2.))
                        .rounded(px(6.))
                        .bg(alpha(tint, 0.1))
                        .border_1()
                        .border_color(alpha(tint, 0.1))
                        .font_family("Consolas")
                        .text_size(px(10.))
                        .font_weight(FontWeight::BLACK)
                        .text_color(tint)
                        .child(format!("{value}s")),
                ),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(Slider::new(state))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .px(px(2.))
                        .text_size(px(7.))
                        .font_weight(FontWeight::BOLD)
                        .text_color(alpha(p.subtle, 0.5))
                        .children(ends.into_iter().map(|text| div().child(text.to_uppercase()))),
                ),
        )
}

fn advanced(radio: &Radio) -> Div {
    let label = |key, fallback| radio.label("settings", key, fallback);
    let settings = &radio.settings;
    let warning = rgb(0xf59e0b);
    div()
        .flex()
        .flex_col()
        .gap_6()
        .child(heading(
            radio,
            label("autoIdentifyAdv", "Auto Identification (Advanced)"),
            label("fineTuneShazam", "Fine-tune song recognition behavior"),
        ))
        .child(
            div()
                .w_full()
                .flex()
                .flex_wrap()
                .gap_3()
                .child(slider_card(
                    radio,
                    label("successCooldown", "Success Cooldown Time"),
                    &radio.sliders.success,
                    settings.auto_identify_cooldown_success,
                    radio.palette.accent,
                    ["10s".into(), label("balanced", "Balanced"), "120s".into()],
                ))
                .child(slider_card(
                    radio,
                    label("failCooldown", "Fail Cooldown Time"),
                    &radio.sliders.fail,
                    settings.auto_identify_cooldown_fail,
                    warning,
                    ["5s".into(), label("rare", "Rarely"), "60s".into()],
                )),
        )
}

fn backup(radio: &Radio, cx: &Context<Radio>) -> Div {
    let label = |key, fallback| radio.label("settings", key, fallback);
    div()
        .flex()
        .flex_col()
        .gap_6()
        .child(heading(
            radio,
            label("tabReset", "Reset & Backup"),
            label("manageData", "Manage your application data"),
        ))
        .child(crate::backups::render(radio, cx))
        .child(crate::backups::danger(radio, cx))
}

fn heading(radio: &Radio, title: SharedString, description: SharedString) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_lg().font_weight(FontWeight::BOLD).child(title))
        .children((!description.is_empty()).then(|| {
            div()
                .text_xs()
                .text_color(radio.palette.subtle)
                .child(description)
        }))
}

type SelectAction = Rc<dyn Fn(&mut Radio, &mut Window, &mut Context<Radio>)>;

fn select(
    radio: &Radio,
    cx: &Context<Radio>,
    id: &'static str,
    caption: SharedString,
    width: f32,
    options: Vec<(SharedString, bool, SelectAction)>,
) -> Div {
    let p = &radio.palette;
    let (hover, accent) = (p.hover, p.accent);
    let open = radio.open_select == Some(id);
    let trigger = div()
        .id(id)
        .w(px(width))
        .h(px(42.))
        .px_4()
        .rounded(px(12.))
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .cursor_pointer()
        .bg(p.surface)
        .border_1()
        .border_color(if open { accent } else { p.border })
        .text_size(px(13.))
        .text_color(p.text)
        .hover(move |style| style.bg(hover))
        .child(div().min_w_0().truncate().child(caption))
        .child(icon(
            if open { "chevron-up" } else { "chevron-down" },
            13.,
            if open { accent } else { p.subtle },
        ))
        .on_click(cx.listener(move |this, _, _, cx| {
            let just_closed = this
                .select_closed
                .is_some_and(|(closed, at)| closed == id && at.elapsed() < Duration::from_millis(250));
            if this.open_select == Some(id) {
                this.open_select = None;
            } else if !just_closed {
                this.open_select = Some(id);
            }
            cx.notify();
        }));

    let list = open.then(|| {
        let area = radio.select_bounds.borrow().get(id).copied().unwrap_or_default();
        let wanted = px((options.len() as f32 * 38. + 10.).min(280.) + 2.);
        let below = radio.window_height - area.bottom() - px(12.);
        let above = area.top() - px(12.);
        let upward = below < wanted && above > below;
        let limit = if upward { above } else { below }.max(px(96.));
        let items = options.into_iter().enumerate().map(|(index, (name, selected, action))| {
            div()
                .id(SharedString::from(format!("{id}-{index}")))
                .h(px(36.))
                .px_3()
                .rounded(px(8.))
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .cursor_pointer()
                .text_size(px(13.))
                .when(selected, |item| {
                    item.bg(alpha(accent, 0.15))
                        .text_color(accent)
                        .font_weight(FontWeight::BOLD)
                })
                .when(!selected, |item| {
                    item.text_color(radio.palette.text)
                        .hover(move |style| style.bg(hover))
                })
                .child(div().min_w_0().truncate().child(name))
                .children(selected.then(|| icon("check", 14., accent)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.open_select = None;
                    action(this, window, cx);
                    cx.notify();
                }))
        });
        deferred(
            anchored()
                .snap_to_window_with_margin(px(8.))
                .anchor(if upward { Corner::BottomLeft } else { Corner::TopLeft })
                .position(if upward {
                    point(area.left(), area.top() - px(4.))
                } else {
                    point(area.left(), area.bottom() + px(4.))
                })
                .child(
                div()
                    .id(SharedString::from(format!("{id}-list")))
                    .occlude()
                    .w(px(width))
                    .rounded(px(12.))
                    .overflow_hidden()
                    .bg(radio.palette.surface)
                    .border_1()
                    .border_color(radio.palette.border)
                    .shadow_lg()
                    .on_mouse_down_out(cx.listener(move |this, _, _, cx| {
                        if this.open_select == Some(id) {
                            this.open_select = None;
                            this.select_closed = Some((id, Instant::now()));
                            cx.notify();
                        }
                    }))
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-scroll")))
                            .max_h(limit.min(px(280.)))
                            .overflow_y_scroll()
                            .p_1()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .children(items),
                    ),
            ),
        )
        .with_priority(1)
    });
    let bounds = radio.select_bounds.clone();
    div()
        .relative()
        .child(trigger)
        .child(
            canvas(
                move |area, _, _| {
                    bounds.borrow_mut().insert(id, area);
                },
                |_, _, _, _| (),
            )
            .absolute()
            .inset_0(),
        )
        .children(list)
}

fn setting_line(radio: &Radio, label: Div, control: impl IntoElement) -> Div {
    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .py_5()
        .border_b_1()
        .border_color(alpha(radio.palette.border, 0.5))
        .child(div().flex_1().min_w_0().child(label))
        .child(div().flex_shrink_0().child(control))
}

fn switch_row(
    radio: &Radio,
    cx: &Context<Radio>,
    id: &'static str,
    title: SharedString,
    desc: SharedString,
    enabled: bool,
    save: fn(&mut Settings, bool),
) -> Div {
    setting_line(
        radio,
        row(radio, title, desc),
        toggle(radio, id, enabled).on_click(cx.listener(move |this, _, window, cx| {
            this.save_settings(|settings| save(settings, !enabled));
            match id {
                "mix-accent" => apply_palette(this, window, cx),
                "skip-ads" if this.settings_error.is_none() => this.restart_playback(cx),
                "discord" => this.sync_desktop(),
                _ => {}
            }
            cx.notify();
        })),
    )
}

fn apply_palette(radio: &mut Radio, window: &Window, cx: &mut Context<Radio>) {
    radio.palette = shared::Palette::apply(
        radio.settings.theme.as_deref(),
        radio.settings.accent_color.as_deref(),
        radio.settings.mix_accent,
        window.appearance(),
        cx,
    );
}

pub(crate) fn reset(radio: &mut Radio, window: &mut Window, cx: &mut Context<Radio>) {
    let Some(directory) = shared::data_directory() else {
        return;
    };
    radio.confirming_reset = false;
    let result = (|| {
        radio.store.replace(&Vec::new())?;
        crate::backend::recognition::history_file(&directory).replace(&Vec::new())?;
        crate::backend::settings::Settings::reset(&directory)
    })();
    match result {
        Ok(settings) => {
            radio.settings = settings;
            radio.set_library(Vec::new());
            radio.stop(cx);
            radio.selected = None;
            radio.horizontal = radio.settings.player_horizontal;
            radio.library_panel_width = 220.;
            radio.player_panel_width = 260.;
            radio.volume = radio.settings.volume;
            radio.sliders.sync(&radio.settings, window, cx);
            let volume = radio.volume;
            radio
                .volume_slider
                .update(cx, |slider, cx| slider.set_value(volume, window, cx));
            radio.translations = shared::translations(radio.settings.language.as_deref());
            radio.palette = shared::Palette::apply(None, None, false, window.appearance(), cx);
            crate::history::refresh(radio);
            radio.select_view(crate::View::Library, window, cx);
        }
        Err(error) => radio.settings_error = Some(error.to_string()),
    }
    cx.notify();
}

fn card(radio: &Radio, title: SharedString) -> Div {
    let p = &radio.palette;
    div()
        .p_4()
        .bg(p.secondary)
        .border_1()
        .border_color(p.border)
        .rounded_lg()
        .flex()
        .flex_col()
        .gap_4()
        .child(div().font_weight(FontWeight::BOLD).text_base().child(title))
}

fn row(radio: &Radio, title: SharedString, description: SharedString) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title),
        )
        .children((!description.is_empty()).then(|| {
            div()
                .text_xs()
                .text_color(radio.palette.muted)
                .child(description)
        }))
}

pub(crate) fn toggle(radio: &Radio, id: &'static str, enabled: bool) -> Stateful<Div> {
    let p = &radio.palette;
    div()
        .id(id)
        .flex()
        .items_center()
        .flex_shrink_0()
        .w(px(40.))
        .h(px(20.))
        .p(px(4.))
        .rounded_full()
        .cursor_pointer()
        .border_1()
        .border_color(if enabled { p.accent } else { alpha(p.border, 0.5) })
        .bg(if enabled { p.accent } else { p.active })
        .when(enabled, |toggle| toggle.justify_end())
        .child(div().size(px(12.)).bg(rgb(0xffffff)).rounded_full())
}

pub(crate) fn equalizer(radio: &Radio, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    card(radio, radio.label("equalizer", "title", "Equalizer"))
        .child(
            div().flex().gap_1().flex_wrap().children(
                [
                    ("preset_flat", "Flat", [0., 0., 0., 0., 0., 0., 0.]),
                    ("preset_bass", "Bass", [6., 4., 1., 0., -1., -1., -2.]),
                    ("preset_treble", "Treble", [-2., -1., 0., 1., 3., 5., 6.]),
                    ("preset_rock", "Rock", [4., 2., -1., -2., 1., 3., 4.]),
                    ("preset_pop", "Pop", [-1., 1., 3., 3., 1., -1., -2.]),
                    ("preset_live", "Live", [3., 0., -2., -2., 0., 2., 4.]),
                    ("preset_classic", "Classic", [3., 2., 0., -1., 0., 2., 3.]),
                    ("preset_vocal", "Vocal", [-2., 0., 2., 4., 3., 1., -1.]),
                ]
                .into_iter()
                .map(|(id, caption, gains)| {
                    radio
                        .action(
                            id,
                            radio.label("equalizer", id, caption),
                            if eq::get_all_gains() == gains {
                                p.accent
                            } else {
                                p.muted
                            },
                        )
                        .on_click(cx.listener(move |_, _, _, cx| {
                            eq::set_all_gains(&gains);
                            cx.notify();
                        }))
                }),
            ),
        )
        .child(
            div()
                .flex()
                .justify_between()
                .child(
                    toggle(radio, "eq-enabled", eq::is_enabled()).on_click(cx.listener(
                        |_, _, _, cx| {
                            eq::set_enabled(!eq::is_enabled());
                            cx.notify();
                        },
                    )),
                )
                .child(
                    radio
                        .action(
                            "eq-reset",
                            radio.label("equalizer", "reset", "Reset"),
                            p.muted,
                        )
                        .on_click(cx.listener(|_, _, _, cx| {
                            eq::set_all_gains(&[0.0; eq::NUM_BANDS]);
                            cx.notify();
                        })),
                ),
        )
        .child(
            div().flex().flex_wrap().gap_2().children(
                eq::BAND_FREQS
                    .into_iter()
                    .zip(eq::get_all_gains())
                    .enumerate()
                    .map(|(index, (band, gain))| {
                        div()
                            .id(index)
                            .w(px(80.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .rounded_md()
                            .bg(p.surface)
                            .py_2()
                            .child(div().text_xs().font_weight(FontWeight::SEMIBOLD).child(
                                if band >= 1000.0 {
                                    format!("{}K", band / 1000.)
                                } else {
                                    format!("{band:.0}")
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(10.))
                                    .text_color(p.muted)
                                    .child(format!("{gain:+.0} dB")),
                            )
                            .child(div().flex().children(
                                [("down", "-", -1.0), ("up", "+", 1.0)].into_iter().map(
                                    |(id, symbol, step)| {
                                        radio.control(id, symbol, false).on_click(cx.listener(
                                            move |_, _, _, cx| {
                                                eq::set_gain(
                                                    index,
                                                    (gain + step).clamp(-12.0, 12.0),
                                                );
                                                cx.notify();
                                            },
                                        ))
                                    },
                                ),
                            ))
                    }),
            ),
        )
}
