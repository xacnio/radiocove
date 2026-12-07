use std::collections::BTreeMap;

use gpui::{prelude::*, *};
#[allow(unused_imports)]
use crate::ui::px;
use crate::backend::stations::Station;

use crate::{visuals::icon, Radio, View};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Categories,
    Locations,
    Languages,
}

impl Group {
    const ALL: [Self; 3] = [Self::Categories, Self::Locations, Self::Languages];

    fn labels(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Categories => ("categories", "Categories", "tags"),
            Self::Locations => ("cities", "Locations", "map-pin"),
            Self::Languages => ("languages", "Languages", "languages"),
        }
    }

    fn values(self, station: &Station) -> impl Iterator<Item = &str> {
        match self {
            Self::Categories => station.tags.as_str(),
            Self::Locations => station.country.as_str(),
            Self::Languages => station.language.as_str(),
        }
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
    }

    pub fn matches(self, station: &Station, name: &str) -> bool {
        self.values(station)
            .any(|value| value.to_lowercase() == name)
    }

    pub fn render(radio: &Radio, cx: &Context<Radio>) -> impl IntoElement {
        let p = &radio.palette;
        div()
            .id("groups")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(Self::ALL.into_iter().map(|group| {
                let (key, title, symbol) = group.labels();
                let expanded = radio.expanded == Some(group);
                let mut values = BTreeMap::<String, (&str, usize)>::new();
                if expanded {
                    for station in &radio.library {
                        for value in group.values(station) {
                            values.entry(value.to_lowercase()).or_insert((value, 0)).1 += 1;
                        }
                    }
                }

                div()
                    .id(key)
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .child(
                        div()
                            .id("expand")
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap_3()
                            .px_3()
                            .h(px(40.))
                            .rounded_lg()
                            .text_color(p.muted)
                            .cursor_pointer()
                            .hover(|style| style.bg(p.hover).text_color(p.text))
                            .child(icon(symbol, 18., p.muted))
                            .child(div().flex_1().child(radio.label("sidebar", key, title)))
                            .child(icon(
                                if expanded {
                                    "chevron-up"
                                } else {
                                    "chevron-down"
                                },
                                14.,
                                p.muted,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.expanded = if expanded { None } else { Some(group) };
                                cx.notify();
                            })),
                    )
                    .children(values.into_iter().map(|(filter, (name, count))| {
                        let name = name.to_owned();
                        let active = radio
                            .filter
                            .as_ref()
                            .is_some_and(|entry| entry.0 == group && entry.1 == filter);
                        div()
                            .id(SharedString::from(filter.clone()))
                            .flex()
                            .flex_shrink_0()
                            .justify_between()
                            .items_center()
                            .gap_2()
                            .pl_8()
                            .pr_3()
                            .py_2()
                            .rounded_md()
                            .cursor_pointer()
                            .text_color(p.muted)
                            .hover(|style| style.bg(p.hover))
                            .when(active, |style| {
                                style.text_color(p.accent).bg(Rgba {
                                    a: 0.12,
                                    ..p.accent
                                })
                            })
                            .child(div().min_w_0().truncate().text_xs().child(name.clone()))
                            .child(div().text_size(px(10.)).child(count.to_string()))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.select_view(View::Library, window, cx);
                                this.filter = Some((group, filter.clone(), name.clone()));
                                cx.notify();
                            }))
                    }))
            }))
    }
}
