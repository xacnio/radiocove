use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use gpui_component::input::{Input, InputState};
use crate::backend::stations::Station;

use crate::{
    image_search::{self, Found},
    visuals::{alpha, icon},
    Radio,
};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Language,
    Tags,
}

pub struct Picker {
    query: Entity<InputState>,
    results: Option<Vec<Found>>,
    busy: bool,
    applying: Option<usize>,
}

pub struct Editor {
    name: Entity<InputState>,
    url: Entity<InputState>,
    country: Entity<InputState>,
    state: Entity<InputState>,
    language_input: Entity<InputState>,
    tag_input: Entity<InputState>,
    favicon: String,
    languages: Vec<String>,
    tags: Vec<String>,
    favorite: bool,
    image_menu: bool,
    picker: Option<Picker>,
    pub station: Station,
    pub existing: bool,
    pub deleting: bool,
    pub error: Option<String>,
    test_status: Option<SharedString>,
    testing: bool,
}

fn split(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_owned)
        .collect()
}

impl Editor {
    pub fn new(
        station: Option<Station>,
        existing: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let station = station.unwrap_or_else(|| Station {
            stationuuid: uuid::Uuid::new_v4().to_string(),
            name: String::new(),
            url_resolved: String::new(),
            ..Station::default()
        });
        let mut make = |value: &str, cx: &mut App| {
            let value = value.to_owned();
            cx.new(|cx| InputState::new(window, cx).default_value(value))
        };
        let name = make(&station.name, cx);
        let url = make(&station.url_resolved, cx);
        let country = make(&station.country, cx);
        let state = make(&station.state, cx);
        let hint = |key: &str| -> SharedString {
            let data = crate::shared::data_directory().unwrap_or_else(|| ".".into());
            let language = crate::backend::settings::Settings::load(&data).language;
            crate::shared::translations(language.as_deref())["editStation"][key]
                .as_str()
                .unwrap_or("Type and press Enter")
                .to_owned()
                .into()
        };
        let (language_hint, tag_hint) = (hint("languagePlaceholder"), hint("tagsPlaceholder"));
        let language_input = cx.new(|cx| InputState::new(window, cx).placeholder(language_hint));
        let tag_input = cx.new(|cx| InputState::new(window, cx).placeholder(tag_hint));
        name.update(cx, |input, cx| input.focus(window, cx));
        Self {
            name,
            url,
            country,
            state,
            language_input,
            tag_input,
            favicon: station.favicon.clone(),
            languages: split(&station.language),
            tags: split(&station.tags),
            favorite: station.is_favorite,
            image_menu: false,
            picker: None,
            station,
            existing,
            deleting: false,
            error: None,
            test_status: None,
            testing: false,
        }
    }

    pub fn draft(&self, error: SharedString, cx: &App) -> Result<Station, SharedString> {
        let read = |field: &Entity<InputState>| field.read(cx).value().trim().to_owned();
        let name = read(&self.name);
        let url = read(&self.url);
        if name.is_empty()
            || !url::Url::parse(&url)
                .is_ok_and(|url| matches!(url.scheme(), "http" | "https") && url.has_host())
        {
            return Err(error);
        }
        // Text still sitting in a tag box counts as a tag.
        let with_pending = |list: &Vec<String>, input: &Entity<InputState>| {
            let mut list = list.clone();
            for item in split(&read(input)) {
                if !list.contains(&item) {
                    list.push(item);
                }
            }
            list.join(",")
        };

        Ok(Station {
            name,
            url_resolved: url,
            favicon: self.favicon.clone(),
            country: read(&self.country),
            state: read(&self.state),
            language: with_pending(&self.languages, &self.language_input),
            tags: with_pending(&self.tags, &self.tag_input),
            is_favorite: self.favorite,
            ..self.station.clone()
        })
    }

    fn pick_image(radio: &mut Radio, window: &mut Window, cx: &mut Context<Radio>) {
        let Some(editor) = &mut radio.editor else {
            return;
        };
        editor.image_menu = false;
        let id = editor.station.stationuuid.clone();
        let Some(cache) = crate::shared::cache_directory() else {
            return;
        };
        let picker = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(radio.label("editStation", "uploadFile", "Upload File")),
        });
        let runtime = radio.runtime.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut files))) = picker.await else {
                return;
            };
            let Some(image) = files.pop() else { return };
            let task = runtime.spawn_blocking(move || -> anyhow::Result<String> {
                std::fs::create_dir_all(&cache)?;
                let destination = cache.join(format!("custom_{}.png", uuid::Uuid::new_v4()));
                image::open(image)?.thumbnail(600, 600).save(&destination)?;
                let value = destination.to_string_lossy().replace('\\', "/");
                Ok(if cfg!(windows) {
                    format!("file:///{value}")
                } else {
                    format!("file://{value}")
                })
            });
            let result = task.await;
            let _ = this.update(cx, |radio, cx| {
                let prefix = radio.label("editStation", "imageUploadError", "Image could not be uploaded: ");
                if let Some(editor) = &mut radio.editor {
                    if editor.station.stationuuid != id {
                        return;
                    }
                    match result {
                        Ok(Ok(path)) => editor.favicon = path,
                        Ok(Err(error)) => editor.error = Some(format!("{prefix}{error}")),
                        Err(error) => editor.error = Some(format!("{prefix}{error}")),
                    };
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn open_picker(radio: &mut Radio, window: &mut Window, cx: &mut Context<Radio>) {
        let Some(editor) = &mut radio.editor else {
            return;
        };
        editor.image_menu = false;
        let name = editor.name.read(cx).value().trim().to_owned();
        let query = if name.is_empty() {
            String::new()
        } else {
            format!("{name} logo")
        };
        let hint = radio.label("editStation", "searchImagePlaceholder", "Search text...");
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(hint)
                .default_value(query)
        });
        input.update(cx, |input, cx| input.focus(window, cx));
        if let Some(editor) = &mut radio.editor {
            editor.picker = Some(Picker {
                query: input,
                results: None,
                busy: false,
                applying: None,
            });
        }
        Self::run_search(radio, window, cx);
    }

    fn run_search(radio: &mut Radio, window: &mut Window, cx: &mut Context<Radio>) {
        let Some(picker) = radio.editor.as_mut().and_then(|editor| editor.picker.as_mut()) else {
            return;
        };
        if picker.busy {
            return;
        }
        let query = picker.query.read(cx).value().trim().to_owned();
        if query.is_empty() {
            let message = radio.label(
                "editStation",
                "searchEmptyAlert",
                "Please enter a radio name first.",
            );
            if let Some(editor) = &mut radio.editor {
                editor.error = Some(message.to_string());
            }
            cx.notify();
            return;
        }
        picker.busy = true;
        picker.results = None;
        cx.notify();
        image_search::search(query, window, cx, |radio, found, cx| {
            if let Some(picker) = radio.editor.as_mut().and_then(|editor| editor.picker.as_mut())
            {
                picker.busy = false;
                picker.results = Some(found);
            }
            cx.notify();
        });
    }

    fn apply_found(radio: &mut Radio, index: usize, cx: &mut Context<Radio>) {
        let Some(picker) = radio.editor.as_mut().and_then(|editor| editor.picker.as_mut()) else {
            return;
        };
        if picker.applying.is_some() {
            return;
        }
        let Some(url) = picker
            .results
            .as_ref()
            .and_then(|results| results.get(index))
            .map(|found| found.url.clone())
        else {
            return;
        };
        picker.applying = Some(index);
        let task = radio.runtime.spawn(image_search::download(url));
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |radio, cx| {
                let prefix = radio.label("editStation", "downloadError", "Download error: ");
                if let Some(editor) = &mut radio.editor {
                    match result {
                        Ok(Ok(path)) => {
                            editor.favicon = path;
                            editor.picker = None;
                        }
                        Ok(Err(error)) => {
                            editor.error = Some(format!("{prefix}{error}"));
                            if let Some(picker) = &mut editor.picker {
                                picker.applying = None;
                            }
                        }
                        Err(error) => {
                            editor.error = Some(format!("{prefix}{error}"));
                            if let Some(picker) = &mut editor.picker {
                                picker.applying = None;
                            }
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn test_stream(radio: &mut Radio, cx: &mut Context<Radio>) {
        let Some(editor) = &mut radio.editor else {
            return;
        };
        if editor.testing {
            return;
        }
        let url = editor.url.read(cx).value().trim().to_owned();
        let id = editor.station.stationuuid.clone();
        editor.testing = true;
        editor.test_status = None;
        let task = radio.runtime.spawn(async move {
            let client = reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(10))
                .build()?;
            let mut response = client.get(url).send().await?.error_for_status()?;
            let html = response
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|header| header.to_str().ok())
                .is_some_and(|value| value.starts_with("text/html"));
            anyhow::ensure!(
                !html && response.chunk().await?.is_some(),
                "Response is not a radio stream"
            );
            Ok::<(), anyhow::Error>(())
        });
        cx.spawn(async move |this, cx| {
            let success = matches!(task.await, Ok(Ok(())));
            let _ = this.update(cx, |radio, cx| {
                let status = if success {
                    radio.label("editStation", "testSuccess", "Connection successful.")
                } else {
                    radio.label("editStation", "testFail", "Failed to connect to stream.")
                };
                if let Some(editor) = &mut radio.editor {
                    if editor.station.stationuuid != id {
                        return;
                    }
                    editor.testing = false;
                    editor.test_status = Some(status);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Enter or comma adds a chip; Backspace on an empty box removes one.
    fn tag_key(
        radio: &mut Radio,
        kind: Kind,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        let Some(editor) = &mut radio.editor else {
            return false;
        };
        let (input, list) = match kind {
            Kind::Language => (editor.language_input.clone(), &mut editor.languages),
            Kind::Tags => (editor.tag_input.clone(), &mut editor.tags),
        };
        let key = event.keystroke.key.as_str();
        let comma = event.keystroke.key_char.as_deref() == Some(",") || key == ",";
        if key == "enter" || comma {
            for item in split(&input.read(cx).value()) {
                if !list.contains(&item) {
                    list.push(item);
                }
            }
            input.update(cx, |input, cx| input.set_value("", window, cx));
            return true;
        }
        if key == "backspace" && input.read(cx).value().is_empty() {
            list.pop();
        }
        false
    }

    fn tag_box(
        &self,
        radio: &Radio,
        cx: &Context<Radio>,
        kind: Kind,
        title: SharedString,
    ) -> Div {
        let p = &radio.palette;
        let (input, list) = match kind {
            Kind::Language => (&self.language_input, &self.languages),
            Kind::Tags => (&self.tag_input, &self.tags),
        };
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_sm().text_color(p.subtle).child(title))
            .child(
                div()
                    .capture_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                        if Self::tag_key(this, kind, event, window, cx) {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .items_center()
                    .min_h(px(38.))
                    .px_2()
                    .py(px(6.))
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .children(list.iter().enumerate().map(|(index, tag)| {
                        div()
                            .flex()
                            .items_center()
                            .gap_1()
                            .px_2()
                            .py(px(2.))
                            .rounded(px(4.))
                            .bg(alpha(p.accent, 0.2))
                            .text_color(p.accent)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tag.clone())
                            .child(
                                div()
                                    .id(SharedString::from(format!(
                                        "tag-remove-{}-{index}",
                                        if kind == Kind::Tags { "t" } else { "l" }
                                    )))
                                    .cursor_pointer()
                                    .child(icon("x", 12., p.accent))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if let Some(editor) = &mut this.editor {
                                            match kind {
                                                Kind::Language => {
                                                    editor.languages.remove(index);
                                                }
                                                Kind::Tags => {
                                                    editor.tags.remove(index);
                                                }
                                            }
                                        }
                                        cx.notify();
                                    })),
                            )
                    }))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(60.))
                            .child(Input::new(input).appearance(false).h(px(24.))),
                    ),
            )
    }

    fn field(
        &self,
        radio: &Radio,
        title: SharedString,
        input: &Entity<InputState>,
    ) -> Div {
        let p = &radio.palette;
        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_sm().text_color(p.subtle).child(title))
            .child(Input::new(input).h(px(38.)).rounded_lg().bg(p.surface))
    }

    fn avatar(&self, radio: &Radio, cx: &Context<Radio>) -> Div {
        let p = &radio.palette;
        let image = crate::artwork::image_source(&self.favicon);
        let letter = self
            .name
            .read(cx)
            .value()
            .chars()
            .next()
            .map_or("?".to_owned(), |first| first.to_uppercase().to_string());
        let item = |id: &'static str, symbol: &'static str, text: SharedString, danger: bool| {
            let color = if danger { p.danger } else { p.text };
            div()
                .id(id)
                .w_full()
                .flex()
                .items_center()
                .gap_2()
                .px_4()
                .py_2()
                .cursor_pointer()
                .text_sm()
                .text_color(color)
                .hover(|style| {
                    style
                        .bg(alpha(if danger { p.danger } else { p.accent }, 0.1))
                        .text_color(if danger { p.danger } else { p.accent })
                })
                .child(icon(symbol, 14., color))
                .child(text)
        };
        div()
            .relative()
            .flex_shrink_0()
            .child(
                div()
                    .id("station-avatar")
                    .group("station-avatar")
                    .relative()
                    .size(px(96.))
                    .rounded_full()
                    .overflow_hidden()
                    .cursor_pointer()
                    .bg(p.surface)
                    .border_2()
                    .border_color(p.border)
                    .shadow_lg()
                    .hover(|style| style.border_color(p.accent))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(match image {
                        Some(source) => img(source)
                            .size_full()
                            .object_fit(ObjectFit::Cover)
                            .into_any_element(),
                        None => div()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(linear_gradient(
                                135.,
                                linear_color_stop(alpha(p.accent, 0.3), 0.),
                                linear_color_stop(alpha(p.accent, 0.1), 1.),
                            ))
                            .text_color(p.accent)
                            .text_size(px(30.))
                            .font_weight(FontWeight::BOLD)
                            .child(letter)
                            .into_any_element(),
                    })
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .bg(rgba(0x00000080))
                            .opacity(0.)
                            .group_hover("station-avatar", |style| style.opacity(1.))
                            .child(icon("camera", 32., rgb(0xffffff))),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.image_menu = !editor.image_menu;
                        }
                        cx.notify();
                    })),
            )
            .children(self.image_menu.then(|| {
                div()
                    .absolute()
                    .top(px(104.))
                    .left_0()
                    .w(px(192.))
                    .py_1()
                    .rounded_lg()
                    .bg(p.surface)
                    .border_1()
                    .border_color(p.border)
                    .shadow_xl()
                    .occlude()
                    .child(
                        item(
                            "image-search",
                            "search",
                            radio.label("editStation", "searchInternet", "Search Web"),
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            Self::open_picker(this, window, cx)
                        })),
                    )
                    .child(
                        item(
                            "image-upload",
                            "upload",
                            radio.label("editStation", "uploadNewImage", "Upload File"),
                            false,
                        )
                        .on_click(cx.listener(|this, _, window, cx| {
                            Self::pick_image(this, window, cx)
                        })),
                    )
                    .children((!self.favicon.is_empty()).then(|| {
                        item(
                            "image-remove",
                            "trash-2",
                            radio.label("editStation", "removeImage", "Delete Image"),
                            true,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            if let Some(editor) = &mut this.editor {
                                editor.favicon.clear();
                                editor.image_menu = false;
                            }
                            cx.notify();
                        }))
                    }))
            }))
    }

    fn picker_view(&self, radio: &Radio, picker: &Picker, cx: &Context<Radio>) -> Div {
        let p = &radio.palette;
        let label = |key, fallback| radio.label("editStation", key, fallback);
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .bg(rgba(0x000000cc))
            .child(
                div()
                    .w_full()
                    .max_w(px(512.))
                    .max_h_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded_xl()
                    .bg(p.secondary)
                    .border_1()
                    .border_color(p.border)
                    .shadow_2xl()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_5()
                            .py_4()
                            .bg(p.surface)
                            .border_b_1()
                            .border_color(p.border)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap_2()
                                    .font_weight(FontWeight::BOLD)
                                    .child(icon("image", 18., p.text))
                                    .child(label("imageSearchModalTitle", "Find Image")),
                            )
                            .child(
                                div()
                                    .id("picker-close")
                                    .cursor_pointer()
                                    .child(icon("x", 20., p.subtle))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(editor) = &mut this.editor {
                                            editor.picker = None;
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .p_5()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .flex()
                                    .gap_2()
                                    .child(
                                        div().flex_1().child(
                                            Input::new(&picker.query)
                                                .h(px(40.))
                                                .rounded_lg()
                                                .bg(p.surface),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .id("picker-search")
                                            .px_5()
                                            .h(px(40.))
                                            .rounded_lg()
                                            .flex()
                                            .items_center()
                                            .flex_shrink_0()
                                            .bg(p.accent)
                                            .text_color(p.primary)
                                            .text_sm()
                                            .font_weight(FontWeight::BOLD)
                                            .shadow_lg()
                                            .when(picker.busy, |button| button.opacity(0.5))
                                            .when(!picker.busy, |button| {
                                                button.cursor_pointer().hover(|style| {
                                                    style.bg(alpha(p.accent, 0.85))
                                                })
                                            })
                                            .child(if picker.busy {
                                                radio.label("apiSearch", "searching", "Searching...")
                                            } else {
                                                label("searchButton", "Search")
                                            })
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                Self::run_search(this, window, cx)
                                            })),
                                    ),
                            )
                            .child(
                                div()
                                    .id("picker-results")
                                    .min_h(px(250.))
                                    .max_h(px(380.))
                                    .overflow_y_scroll()
                                    .p_3()
                                    .rounded_lg()
                                    .bg(p.surface)
                                    .border_1()
                                    .border_color(p.border)
                                    .child(match &picker.results {
                                        None => div()
                                            .py(px(64.))
                                            .flex()
                                            .flex_col()
                                            .items_center()
                                            .gap_3()
                                            .opacity(0.5)
                                            .text_sm()
                                            .text_color(p.subtle)
                                            .child(icon("search", 32., p.subtle))
                                            .child(radio.label(
                                                "apiSearch",
                                                "startSearching",
                                                "Start searching",
                                            )),
                                        Some(results) if results.is_empty() => div()
                                            .py(px(64.))
                                            .flex()
                                            .justify_center()
                                            .text_sm()
                                            .text_color(p.subtle)
                                            .child(label("imageNotFound", "No images found.")),
                                        Some(results) => div()
                                            .flex()
                                            .flex_wrap()
                                            .gap_3()
                                            .children(results.iter().enumerate().map(
                                                |(index, found)| {
                                                    let downloading = picker.applying == Some(index);
                                                    div()
                                                        .id(("found", index))
                                                        .relative()
                                                        .size(px(99.))
                                                        .rounded_lg()
                                                        .overflow_hidden()
                                                        .cursor_pointer()
                                                        .bg(rgba(0x00000033))
                                                        .border_2()
                                                        .border_color(transparent_black())
                                                        .hover(|style| style.border_color(p.accent))
                                                        .child(
                                                            img(found.image.clone())
                                                                .size_full()
                                                                .object_fit(ObjectFit::Cover),
                                                        )
                                                        .children(downloading.then(|| {
                                                            div()
                                                                .absolute()
                                                                .inset_0()
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .bg(rgba(0x00000099))
                                                                .text_size(px(10.))
                                                                .font_weight(FontWeight::BOLD)
                                                                .text_color(rgb(0xffffff))
                                                                .child(label(
                                                                    "downloading",
                                                                    "Downloading...",
                                                                ))
                                                        }))
                                                        .on_click(cx.listener(move |this, _, _, cx| {
                                                            Self::apply_found(this, index, cx)
                                                        }))
                                                },
                                            )),
                                    }),
                            ),
                    ),
            )
    }

    pub fn render(&self, radio: &Radio, cx: &Context<Radio>) -> impl IntoElement {
        let p = &radio.palette;
        let title = if self.deleting {
            radio.label("app", "deleteRadioTitle", "Delete Radio")
        } else if self.existing {
            radio.label("editStation", "editTitle", "Edit Radio")
        } else {
            radio.label("editStation", "newTitle", "Add New Radio")
        };
        let label = |key, fallback| radio.label("editStation", key, fallback);

        let form = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                div()
                    .flex()
                    .gap(px(20.))
                    .items_start()
                    .child(self.avatar(radio, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .child(self.field(
                                radio,
                                label("nameLabel", "Radio Name (Required)"),
                                &self.name,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .gap_3()
                                    .child(self.field(
                                        radio,
                                        label("countryLabel", "Country"),
                                        &self.country,
                                    ))
                                    .child(self.field(
                                        radio,
                                        label("stateLabel", "State"),
                                        &self.state,
                                    )),
                            ),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .text_color(p.subtle)
                            .child(label("urlLabel", "Stream URL (Required)")),
                    )
                    .child(
                        div()
                            .flex()
                            .gap_2()
                            .child(
                                div().flex_1().child(
                                    Input::new(&self.url).h(px(38.)).rounded_lg().bg(p.surface),
                                ),
                            )
                            .child(
                                radio
                                    .action(
                                        "test-stream",
                                        if self.testing {
                                            label("testingUrl", "Testing...")
                                        } else {
                                            label("testUrl", "Test")
                                        },
                                        p.accent,
                                    )
                                    .h(px(38.))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        Self::test_stream(this, cx)
                                    })),
                            ),
                    )
                    .children(self.test_status.clone().map(|status| {
                        div().text_xs().text_color(p.subtle).child(status)
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .child(self.tag_box(
                        radio,
                        cx,
                        Kind::Language,
                        label("languageLabel", "Language"),
                    ))
                    .child(self.tag_box(
                        radio,
                        cx,
                        Kind::Tags,
                        label("tagsLabel", "Tags"),
                    )),
            )
            .child(
                div()
                    .id("favorite-check")
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .child(
                        div()
                            .size(px(16.))
                            .rounded(px(4.))
                            .border_1()
                            .border_color(if self.favorite { p.accent } else { p.border })
                            .bg(if self.favorite { p.accent } else { p.surface })
                            .flex()
                            .items_center()
                            .justify_center()
                            .children(self.favorite.then(|| icon("check", 12., p.primary))),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(label("addToFavorites", "Add to Favorites")),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(editor) = &mut this.editor {
                            editor.favorite = !editor.favorite;
                        }
                        cx.notify();
                    })),
            );

        let confirm = div().text_sm().text_color(p.muted).child(radio.label(
            "app",
            "deleteRadioMsg",
            "Are you sure you want to delete this radio?",
        ));

        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000080))
            .p_4()
            .child(
                div()
                    .w_full()
                    .max_w(px(576.))
                    .max_h_full()
                    .flex()
                    .flex_col()
                    .overflow_hidden()
                    .rounded_xl()
                    .bg(p.secondary)
                    .border_1()
                    .border_color(p.border)
                    .shadow_2xl()
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_between()
                            .px_5()
                            .py_4()
                            .bg(p.surface)
                            .border_b_1()
                            .border_color(p.border)
                            .child(div().text_lg().font_weight(FontWeight::BOLD).child(title))
                            .child(
                                div()
                                    .id("cancel")
                                    .px_5()
                                    .py_2()
                                    .cursor_pointer()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .hover(|style| style.text_color(p.text))
                                    .text_color(p.subtle)
                                    .child(radio.label("apiSearch", "cancel", "Cancel"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Some(editor) = this
                                            .editor
                                            .as_mut()
                                            .filter(|editor| editor.deleting)
                                        {
                                            editor.deleting = false;
                                            editor.error = None;
                                        } else {
                                            this.editor = None;
                                        }
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .id("station-editor")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .p_5()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(if self.deleting { confirm } else { form })
                            .children(self.error.as_ref().map(|message| {
                                div().text_xs().text_color(p.danger).child(message.clone())
                            }))
                            .child(
                                div()
                                    .id("save-radio")
                                    .w_full()
                                    .py(px(10.))
                                    .mt_2()
                                    .rounded_lg()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .bg(if self.deleting { p.danger } else { p.accent })
                                    .hover(|style| {
                                        style.bg(alpha(
                                            if self.deleting { p.danger } else { p.accent },
                                            0.85,
                                        ))
                                    })
                                    .text_color(if self.deleting {
                                        rgb(0xffffff)
                                    } else {
                                        p.primary
                                    })
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child(if self.deleting {
                                        radio.label("common", "delete", "Delete")
                                    } else {
                                        label("save", "Save")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| this.save_editor(cx))),
                            ),
                    ),
            )
            .children(
                self.picker
                    .as_ref()
                    .map(|picker| self.picker_view(radio, picker, cx)),
            )
    }
}
