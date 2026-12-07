use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicU32, Ordering},
        Arc,
    },
    time::Duration,
};

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use crate::backend::backup::{self, BackupMetadata, BackupOptions};

use crate::{
    history, shared,
    toast::Toast,
    visuals::{alpha, icon},
    Radio,
};

const BLUE: u32 = 0x60a5fa;

#[derive(Clone, Copy, PartialEq)]
enum Task {
    Export,
    Analyze,
    Import,
}

#[derive(Clone, Copy)]
struct Choice {
    radios: bool,
    images: bool,
    songs: bool,
}

impl Choice {
    fn any(self) -> bool {
        self.radios || self.images || self.songs
    }

    fn options(self) -> BackupOptions {
        BackupOptions {
            include_radios: self.radios,
            include_songs: self.songs,
            include_images: self.images,
        }
    }
}

pub struct Backup {
    export_open: bool,
    export: Choice,
    import: Choice,
    metadata: Option<BackupMetadata>,
    task: Option<Task>,
    hover: Option<&'static str>,
    progress: Arc<AtomicU32>,
}

impl Default for Backup {
    fn default() -> Self {
        let all = Choice {
            radios: true,
            images: true,
            songs: true,
        };
        Self {
            export_open: false,
            export: all,
            import: all,
            metadata: None,
            task: None,
            hover: None,
            progress: Arc::new(AtomicU32::new(0)),
        }
    }
}

fn spinner(color: Rgba) -> AnyElement {
    svg()
        .path("icons/refresh-cw.svg")
        .size(px(14.))
        .flex_shrink_0()
        .text_color(color)
        .with_animation(
            "backup-spin",
            Animation::new(Duration::from_secs(1)).repeat(),
            |svg, progress| svg.with_transformation(Transformation::rotate(percentage(progress))),
        )
        .into_any_element()
}

fn divider(text: SharedString, tint: Rgba, line: Rgba) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .px_2()
        .child(div().h(px(1.)).flex_1().bg(line))
        .child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::BLACK)
                .text_color(tint)
                .child(text.to_uppercase()),
        )
        .child(div().h(px(1.)).flex_1().bg(line))
}

fn checkbox(
    radio: &Radio,
    cx: &Context<Radio>,
    id: &'static str,
    text: SharedString,
    checked: bool,
    disabled: bool,
    change: fn(&mut Backup, bool),
) -> Stateful<Div> {
    let p = &radio.palette;
    div()
        .id(id)
        .flex()
        .items_center()
        .gap_3()
        .py(px(6.))
        .when(disabled, |row| row.opacity(0.3))
        .when(!disabled, |row| row.cursor_pointer())
        .child(
            div()
                .size(px(20.))
                .rounded(px(6.))
                .border_2()
                .flex()
                .items_center()
                .justify_center()
                .border_color(if checked { p.accent } else { alpha(p.border, 0.5) })
                .bg(if checked {
                    p.accent
                } else {
                    alpha(p.surface, 0.3)
                })
                .when(checked, |boxed| boxed.child(icon("check", 14., p.primary))),
        )
        .child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(if checked { p.text } else { p.subtle })
                .child(text),
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            if !disabled {
                change(&mut this.backup, !checked);
                cx.notify();
            }
        }))
}

fn close_button(radio: &Radio, cx: &Context<Radio>, id: &'static str, close: fn(&mut Backup)) -> Stateful<Div> {
    let p = &radio.palette;
    div()
        .id(id)
        .p(px(6.))
        .rounded_lg()
        .cursor_pointer()
        .hover(|style| style.bg(p.hover))
        .child(icon("x", 14., p.subtle))
        .on_click(cx.listener(move |this, _, _, cx| {
            if this.backup.task.is_none() {
                close(&mut this.backup);
                cx.notify();
            }
        }))
}

fn caption(text: SharedString, tint: Rgba) -> Div {
    div()
        .text_size(px(10.))
        .font_weight(FontWeight::BLACK)
        .text_color(tint)
        .child(text.to_uppercase())
}

fn options_panel(radio: &Radio, children: impl IntoIterator<Item = Stateful<Div>>) -> Div {
    let p = &radio.palette;
    div()
        .flex()
        .flex_col()
        .gap_1()
        .py(px(12.))
        .px_4()
        .rounded_xl()
        .bg(alpha(p.surface, 0.5))
        .border_1()
        .border_color(alpha(p.border, 0.2))
        .children(children)
}

fn progress_bar(radio: &Radio, tint: Rgba, percent: u32) -> Div {
    div()
        .w_full()
        .h(px(4.))
        .rounded_full()
        .overflow_hidden()
        .bg(alpha(radio.palette.active, 0.5))
        .child(
            div()
                .h_full()
                .w(relative(percent.min(100) as f32 / 100.))
                .bg(tint),
        )
}

/// Intro card shown before a backup step.
#[allow(clippy::too_many_arguments)]
fn intro(
    radio: &Radio,
    title: SharedString,
    description: SharedString,
    symbol: &'static str,
    action_symbol: &'static str,
    action_text: SharedString,
    tint: Rgba,
    id: &'static str,
    start: impl Fn(&mut Radio, &mut Context<Radio>) + 'static,
    cx: &Context<Radio>,
) -> Stateful<Div> {
    let p = &radio.palette;
    let hovered = radio.backup.hover == Some(id);
    div()
        .id(id)
        .flex()
        .flex_col()
        .flex_1()
        .gap(px(20.))
        .child(
            div()
                .flex_1()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(icon(symbol, 14., tint))
                        .child(title),
                )
                .child(
                    div()
                        .text_size(px(11.))
                        .line_height(px(18.))
                        .text_color(p.subtle)
                        .child(description),
                ),
        )
        .child(
            div()
                .h(px(90.))
                .rounded_xl()
                .flex()
                .items_center()
                .justify_center()
                .bg(alpha(p.surface, 0.3))
                .border_1()
                .border_color(alpha(p.border, 0.3))
                .child(icon(symbol, 28., alpha(tint, 0.2))),
        )
        .child(
            div()
                .id(SharedString::from(format!("{id}-action")))
                .w_full()
                .py(px(10.))
                .rounded_xl()
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .cursor_pointer()
                .bg(if hovered { tint } else { alpha(tint, 0.1) })
                .text_size(px(12.))
                .font_weight(FontWeight::BOLD)
                .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                    this.backup.hover = over.then_some(id);
                    cx.notify();
                }))
                .child(
                    svg()
                        .path(format!("icons/{action_symbol}.svg"))
                        .size(px(14.))
                        .flex_shrink_0()
                        .text_color(if hovered { p.primary } else { tint }),
                )
                .child(
                    div()
                        .text_color(if hovered { p.primary } else { tint })
                        .child(action_text),
                )
                .on_click(cx.listener(move |this, _, _, cx| start(this, cx))),
        )
}

fn confirm_button(
    radio: &Radio,
    id: &'static str,
    tint: Rgba,
    busy: bool,
    percent: u32,
    symbol: &'static str,
    text: SharedString,
) -> Stateful<Div> {
    let p = &radio.palette;
    div()
        .id(id)
        .w_full()
        .py(px(10.))
        .rounded_xl()
        .flex()
        .items_center()
        .justify_center()
        .gap_2()
        .bg(tint)
        .text_color(p.primary)
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .shadow_lg()
        .when(busy, |button| button.opacity(0.5))
        .when(!busy, |button| {
            button
                .cursor_pointer()
                .hover(|style| style.bg(alpha(tint, 0.85)))
        })
        .child(if busy {
            spinner(p.primary)
        } else {
            icon(symbol, 14., p.primary).into_any_element()
        })
        .child(if busy {
            SharedString::from(format!("{percent}%"))
        } else {
            text
        })
}

pub fn render(radio: &Radio, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    let label = |key, fallback| radio.label("settings", key, fallback);
    let backup = &radio.backup;
    let percent = backup.progress.load(Ordering::Relaxed);
    let blue = rgb(BLUE);

    let exporting = backup.task == Some(Task::Export);
    let importing = backup.task == Some(Task::Import);
    let analyzing = backup.task == Some(Task::Analyze);

    let export_box = if !backup.export_open {
        intro(
            radio,
            label("exportBackup", "Export (Backup)"),
            label(
                "exportDesc",
                "Backup all your custom radios, favorites, and song history into a single .zip file.",
            ),
            "download",
            "download",
            label("prepareExport", "Prepare Export"),
            p.accent,
            "export-intro",
            |this, cx| {
                this.backup.export_open = true;
                cx.notify();
            },
            cx,
        )
        .into_any_element()
    } else {
        let choice = backup.export;
        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(px(20.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(caption(label("exportBackup", "Export (Backup)"), p.accent))
                    .child(close_button(radio, cx, "export-close", |backup| {
                        backup.export_open = false
                    })),
            )
            .child(options_panel(
                radio,
                [
                    checkbox(
                        radio,
                        cx,
                        "export-radios",
                        label("includeRadios", "Include Custom Radios"),
                        choice.radios,
                        false,
                        |backup, value| backup.export.radios = value,
                    ),
                    checkbox(
                        radio,
                        cx,
                        "export-images",
                        label("includeImages", "Include Station Images"),
                        choice.images,
                        !choice.radios,
                        |backup, value| backup.export.images = value,
                    ),
                    checkbox(
                        radio,
                        cx,
                        "export-songs",
                        label("includeSongs", "Include Song History"),
                        choice.songs,
                        false,
                        |backup, value| backup.export.songs = value,
                    ),
                ],
            ))
            .child(
                confirm_button(
                    radio,
                    "export-save",
                    p.accent,
                    exporting,
                    percent,
                    "save",
                    label("saveBackup", "Save Backup File"),
                )
                .on_click(cx.listener(|this, _, _, cx| this.backup_export(cx))),
            )
            .children(exporting.then(|| progress_bar(radio, p.accent, percent)))
            .into_any_element()
    };

    let import_box = match &backup.metadata {
        None => {
            let mut card = intro(
                radio,
                label("importBackup", "Import (Restore)"),
                label(
                    "importDesc",
                    "Restore a previously taken backup file (.zip) to the system. This will overwrite current data.",
                ),
                "upload",
                "plus",
                label("selectFile", "Select File"),
                blue,
                "import-intro",
                |this, cx| this.backup_pick(cx),
                cx,
            );
            if analyzing {
                card = card.opacity(0.5);
            }
            card.into_any_element()
        }
        Some(metadata) => {
            let choice = backup.import;
            let name = metadata
                .path
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or_default()
                .to_owned();
            div()
                .flex()
                .flex_col()
                .flex_1()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(caption(label("backupAnalysis", "Backup File Analysis"), blue))
                        .child(close_button(radio, cx, "import-close", |backup| {
                            backup.metadata = None
                        })),
                )
                .child(options_panel(
                    radio,
                    [
                        checkbox(
                            radio,
                            cx,
                            "import-radios",
                            format!(
                                "{} ({})",
                                label("includeRadios", "Include Custom Radios"),
                                metadata.radio_count
                            )
                            .into(),
                            choice.radios,
                            metadata.radio_count == 0,
                            |backup, value| backup.import.radios = value,
                        ),
                        checkbox(
                            radio,
                            cx,
                            "import-images",
                            label("includeImages", "Include Station Images"),
                            choice.images,
                            !choice.radios || !metadata.has_images,
                            |backup, value| backup.import.images = value,
                        ),
                        checkbox(
                            radio,
                            cx,
                            "import-songs",
                            format!(
                                "{} ({})",
                                label("includeSongs", "Include Song History"),
                                metadata.song_count
                            )
                            .into(),
                            choice.songs,
                            metadata.song_count == 0,
                            |backup, value| backup.import.songs = value,
                        ),
                    ],
                ))
                .child(
                    confirm_button(
                        radio,
                        "import-start",
                        blue,
                        importing,
                        percent,
                        "check",
                        label("startRestore", "Start Restore"),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.backup_restore(cx))),
                )
                .children(importing.then(|| progress_bar(radio, blue, percent)))
                .child(
                    div()
                        .w_full()
                        .truncate()
                        .text_center()
                        .text_size(px(10.))
                        .italic()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(alpha(blue, 0.8))
                        .child(name),
                )
                .into_any_element()
        }
    };

    let panel = |content: AnyElement| {
        div()
            .flex_1()
            .min_w(px(200.))
            .p_6()
            .rounded_2xl()
            .bg(p.secondary)
            .flex()
            .flex_col()
            .min_h(px(280.))
            .child(content)
    };

    div()
        .flex()
        .flex_col()
        .gap_4()
        .child(divider(
            label("backupRestore", "Backup and Restore"),
            alpha(p.subtle, 0.5),
            alpha(p.border, 0.3),
        ))
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap_4()
                .child(panel(export_box))
                .child(panel(import_box)),
        )
}

pub fn danger(radio: &Radio, cx: &Context<Radio>) -> Div {
    let p = &radio.palette;
    let label = |key, fallback| radio.label("settings", key, fallback);
    let red = p.danger;
    div()
        .flex()
        .flex_col()
        .gap_4()
        .pt_4()
        .child(divider(
            label("dangerZone", "DANGER ZONE"),
            alpha(red, 0.4),
            alpha(red, 0.1),
        ))
        .child(
            div()
                .p_6()
                .rounded_2xl()
                .bg(alpha(red, 0.05))
                .border_1()
                .border_color(alpha(red, 0.2))
                .flex()
                .flex_wrap()
                .items_start()
                .justify_between()
                .gap_6()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(240.))
                        .flex()
                        .flex_col()
                        .gap_2()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap_2()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(red)
                                .child(icon("refresh-cw", 14., red))
                                .child(label("resetSetup", "Reset Setup")),
                        )
                        .child(
                            div()
                                .text_xs()
                                .line_height(px(20.))
                                .text_color(alpha(p.subtle, 0.8))
                                .child(label(
                                    "resetSetupWarning2",
                                    "Permanently deletes all your radios, favorites, song history, and custom settings. This action cannot be undone.",
                                )),
                        ),
                )
                .child(if radio.confirming_reset {
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            div()
                                .id("cancel-reset")
                                .px_5()
                                .py(px(10.))
                                .rounded_xl()
                                .cursor_pointer()
                                .bg(p.surface)
                                .hover(|style| style.bg(p.hover))
                                .text_size(px(12.))
                                .font_weight(FontWeight::BOLD)
                                .child(radio.label("common", "cancel", "Cancel"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.confirming_reset = false;
                                    cx.notify();
                                })),
                        )
                        .child(
                            danger_button("confirm-reset", red, label("factoryReset", "Factory Reset"))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    crate::settings::reset(this, window, cx)
                                })),
                        )
                } else {
                    div().child(
                        danger_button("factory-reset", red, label("factoryReset", "Factory Reset"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirming_reset = true;
                                cx.notify();
                            })),
                    )
                }),
        )
}

fn danger_button(id: &'static str, red: Rgba, text: SharedString) -> Stateful<Div> {
    div()
        .id(id)
        .px_5()
        .py(px(10.))
        .rounded_xl()
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .bg(red)
        .hover(|style| style.bg(alpha(red, 0.85)))
        .text_color(rgb(0xffffff))
        .text_size(px(12.))
        .font_weight(FontWeight::BOLD)
        .shadow_lg()
        .child(text)
}

impl Radio {
    /// Redraws the progress bar while the blocking job runs.
    fn backup_ticker(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(80))
                .await;
            let running = this
                .update(cx, |radio, cx| {
                    cx.notify();
                    radio.backup.task.is_some()
                })
                .unwrap_or(false);
            if !running {
                break;
            }
        })
        .detach();
    }

    fn backup_error(&mut self, title: SharedString, message: SharedString, cx: &mut Context<Self>) {
        self.toast(Toast::error(title, message), cx);
    }

    fn backup_export(&mut self, cx: &mut Context<Self>) {
        if self.backup.task.is_some() {
            return;
        }
        let choice = self.backup.export;
        if !choice.any() {
            let title = self.label("app", "error", "Error");
            let message = self.label(
                "settings",
                "selectOneItem",
                "Please select at least one item to proceed.",
            );
            self.backup_error(title, message, cx);
            return;
        }
        let Some(data_dir) = shared::data_directory() else {
            return;
        };
        let cache_dir = shared::cache_directory().unwrap_or_else(|| data_dir.join("images"));
        let path = cx.prompt_for_new_path(
            &dirs::download_dir().unwrap_or_else(|| data_dir.clone()),
            Some("radiocove_backup.zip"),
        );
        let library = self.store.clone();
        let handle = self.runtime.clone();
        let progress = self.backup.progress.clone();
        progress.store(0, Ordering::Relaxed);
        self.backup.task = Some(Task::Export);
        self.backup_ticker(cx);
        cx.spawn(async move |this, cx| {
            let result = match path.await {
                Ok(Ok(Some(path))) => Some(
                    handle
                        .spawn_blocking(move || {
                            backup::export(
                                &path,
                                &data_dir,
                                &cache_dir,
                                &library,
                                choice.options(),
                                |percent| progress.store(percent, Ordering::Relaxed),
                            )
                        })
                        .await,
                ),
                _ => None,
            };
            let _ = this.update(cx, |radio, cx| {
                radio.backup.task = None;
                match result {
                    None => {}
                    Some(Ok(Ok(()))) => {
                        let title = radio.label("settings", "exportSuccessTitle", "Export Completed");
                        let message = radio.label(
                            "settings",
                            "exportSuccessMsg",
                            "Backup file saved successfully.",
                        );
                        radio.toast(Toast::success(title, message), cx);
                    }
                    Some(Ok(Err(error))) => {
                        let title = radio.label("settings", "exportErrorTitle", "Backup Error");
                        radio.backup_error(title, error.to_string().into(), cx);
                    }
                    Some(Err(error)) => {
                        let title = radio.label("settings", "exportErrorTitle", "Backup Error");
                        radio.backup_error(title, error.to_string().into(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn backup_pick(&mut self, cx: &mut Context<Self>) {
        if self.backup.task.is_some() {
            return;
        }
        let path = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(self.label("settings", "selectFile", "Select File")),
        });
        let handle = self.runtime.clone();
        self.backup.task = Some(Task::Analyze);
        cx.spawn(async move |this, cx| {
            let result = match path.await {
                Ok(Ok(Some(mut paths))) => match paths.pop() {
                    Some(path) => Some(handle.spawn_blocking(move || backup::analyze(&path)).await),
                    None => None,
                },
                _ => None,
            };
            let _ = this.update(cx, |radio, cx| {
                radio.backup.task = None;
                match result {
                    None => {}
                    Some(Ok(Ok(metadata))) => {
                        radio.backup.import = Choice {
                            radios: metadata.radio_count > 0,
                            songs: metadata.song_count > 0,
                            images: metadata.has_images,
                        };
                        radio.backup.metadata = Some(metadata);
                    }
                    Some(result) => {
                        let message = match result {
                            Ok(Err(error)) => error.to_string(),
                            Err(error) => error.to_string(),
                            Ok(Ok(_)) => String::new(),
                        };
                        let title =
                            radio.label("settings", "analysisErrorTitle", "Analysis Error");
                        let prefix = radio.label("settings", "analysisErrorMsg", "");
                        radio.backup_error(title, format!("{prefix}{message}").into(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn backup_restore(&mut self, cx: &mut Context<Self>) {
        if self.backup.task.is_some() {
            return;
        }
        let Some(path) = self
            .backup
            .metadata
            .as_ref()
            .map(|metadata| PathBuf::from(&metadata.path))
        else {
            return;
        };
        let choice = self.backup.import;
        if !choice.any() {
            let title = self.label("app", "error", "Error");
            let message = self.label(
                "settings",
                "selectOneItem",
                "Please select at least one item to proceed.",
            );
            self.backup_error(title, message, cx);
            return;
        }
        let Some(data_dir) = shared::data_directory() else {
            return;
        };
        let cache_dir = shared::cache_directory().unwrap_or_else(|| data_dir.join("images"));
        let library = self.store.clone();
        let progress = self.backup.progress.clone();
        progress.store(0, Ordering::Relaxed);
        self.backup.task = Some(Task::Import);
        self.backup_ticker(cx);
        let request = self.runtime.spawn_blocking(move || {
            backup::restore(&path, &data_dir, &cache_dir, &library, choice.options(), |percent| {
                progress.store(percent, Ordering::Relaxed)
            })
        });
        cx.spawn(async move |this, cx| {
            let result = request.await;
            let _ = this.update(cx, |radio, cx| {
                radio.backup.task = None;
                match result {
                    Ok(Ok(())) => {
                        if let Ok(stations) = radio.store.read() {
                            radio.set_library(stations);
                        }
                        history::refresh(radio);
                        radio.backup.metadata = None;
                        let title = radio.label("settings", "importSuccessTitle", "Import Completed");
                        let message = radio.label(
                            "settings",
                            "importSuccessMsg",
                            "Backup file restored successfully.",
                        );
                        radio.toast(Toast::success(title, message), cx);
                    }
                    Ok(Err(error)) => {
                        let title = radio.label("settings", "importErrorTitle", "Restore Error");
                        radio.backup_error(title, error.to_string().into(), cx);
                    }
                    Err(error) => {
                        let title = radio.label("settings", "importErrorTitle", "Restore Error");
                        radio.backup_error(title, error.to_string().into(), cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}
