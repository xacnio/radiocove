//! Limited Markdown for untrusted release notes: size-capped, and nothing is fetched or opened.

use std::ops::Range;

use gpui::{prelude::*, *};

use crate::{ui::px, visuals::alpha, Radio};

const MAX_BYTES: usize = 16 * 1024;
const MAX_LINES: usize = 300;
const MAX_LINE_CHARS: usize = 1200;
const MAX_SPANS: usize = 40;
const MAX_INDENT: usize = 3;

type Spans = Vec<(Range<usize>, HighlightStyle)>;

fn visible(character: char) -> bool {
    if character == '\t' {
        return true;
    }
    !(character.is_control()
        || matches!(
            character,
            '\u{200b}'..='\u{200f}'
                | '\u{202a}'..='\u{202e}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}'
                | '\u{feff}'
        ))
}

/// Cuts `source` to at most `max` bytes on a character boundary.
fn limit(source: &str, max: usize) -> &str {
    if source.len() <= max {
        return source;
    }
    let mut end = max;
    while !source.is_char_boundary(end) {
        end -= 1;
    }
    &source[..end]
}

/// Plain text plus styled ranges; link targets are dropped.
fn inline(source: &str, radio: &Radio) -> (String, Spans) {
    let p = &radio.palette;
    let mut text = String::with_capacity(source.len());
    let mut spans: Spans = Vec::new();
    let mut rest = source;

    while let Some(character) = rest.chars().next() {
        let styled = if spans.len() >= MAX_SPANS {
            None
        } else if let Some(body) = rest.strip_prefix("**").or_else(|| rest.strip_prefix("__")) {
            let marker = &rest[..2];
            body.find(marker).filter(|end| *end > 0).map(|end| {
                (
                    &body[..end],
                    end + 4,
                    HighlightStyle {
                        font_weight: Some(FontWeight::BOLD),
                        color: Some(p.text.into()),
                        ..Default::default()
                    },
                )
            })
        } else if let Some(body) = rest.strip_prefix('`') {
            body.find('`').filter(|end| *end > 0).map(|end| {
                (
                    &body[..end],
                    end + 2,
                    HighlightStyle {
                        color: Some(p.accent.into()),
                        background_color: Some(alpha(p.accent, 0.1).into()),
                        ..Default::default()
                    },
                )
            })
        } else if let Some(body) = rest.strip_prefix('*') {
            body.find('*').filter(|end| *end > 0).map(|end| {
                (
                    &body[..end],
                    end + 2,
                    HighlightStyle {
                        font_style: Some(FontStyle::Italic),
                        ..Default::default()
                    },
                )
            })
        } else if let Some(body) = rest.strip_prefix('[') {
            body.find("](").and_then(|close| {
                let target = &body[close + 2..];
                target.find(')').map(|end| {
                    (
                        &body[..close],
                        1 + close + 2 + end + 1,
                        HighlightStyle {
                            color: Some(p.accent.into()),
                            ..Default::default()
                        },
                    )
                })
            })
        } else {
            None
        };

        match styled {
            Some((content, consumed, style)) => {
                let start = text.len();
                text.push_str(content);
                if text.len() > start {
                    spans.push((start..text.len(), style));
                }
                rest = &rest[consumed..];
            }
            None => {
                text.push(character);
                rest = &rest[character.len_utf8()..];
            }
        }
    }
    (text, spans)
}

fn paragraph(radio: &Radio, source: &str, size: f32, weight: FontWeight, color: Rgba) -> Div {
    let (text, spans) = inline(source, radio);
    div()
        .text_size(px(size))
        .line_height(px(size * 1.55))
        .font_weight(weight)
        .text_color(color)
        .child(StyledText::new(text).with_highlights(spans))
}

pub fn render(radio: &Radio, source: &str) -> Div {
    let p = &radio.palette;
    let mut column = div().flex().flex_col().gap(px(6.));
    let clean: String = limit(source, MAX_BYTES).chars().filter(|c| visible(*c) || *c == '\n').collect();
    for raw in clean.lines().take(MAX_LINES) {
        let line: String = raw.trim_end().chars().take(MAX_LINE_CHARS).collect();
        let trimmed = line.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let indent = ((line.len() - trimmed.len()) / 2).min(MAX_INDENT) as f32;
        if trimmed.len() >= 3 && trimmed.chars().all(|c| matches!(c, '-' | '*' | '_')) {
            column = column.child(div().my(px(4.)).h(px(1.)).bg(alpha(p.border, 0.8)));
        } else if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|c| *c == '#').count().min(3);
            let content = trimmed.trim_start_matches('#').trim();
            let (size, weight) = match level {
                1 => (16., FontWeight::EXTRA_BOLD),
                2 => (14.5, FontWeight::BOLD),
                _ => (13., FontWeight::BOLD),
            };
            column = column.child(
                paragraph(radio, content, size, weight, p.text)
                    .mt(px(if level <= 2 { 6. } else { 2. })),
            );
        } else if let Some(item) = ["- ", "* ", "+ "]
            .iter()
            .find_map(|marker| trimmed.strip_prefix(marker))
        {
            column = column.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .pl(px(4. + indent * 14.))
                    .child(
                        div()
                            .mt(px(8.))
                            .size(px(4.))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(alpha(p.accent, 0.8)),
                    )
                    .child(
                        paragraph(radio, item, 13., FontWeight::NORMAL, p.subtle)
                            .flex_1()
                            .min_w_0(),
                    ),
            );
        } else if let Some((number, item)) = trimmed.split_once(". ").filter(|(number, _)| {
            !number.is_empty() && number.len() <= 3 && number.chars().all(|c| c.is_ascii_digit())
        }) {
            column = column.child(
                div()
                    .flex()
                    .gap(px(8.))
                    .pl(px(4. + indent * 14.))
                    .child(
                        div()
                            .w(px(18.))
                            .flex_shrink_0()
                            .text_size(px(12.))
                            .line_height(px(20.))
                            .font_weight(FontWeight::BOLD)
                            .text_color(alpha(p.accent, 0.9))
                            .child(format!("{number}.")),
                    )
                    .child(
                        paragraph(radio, item, 13., FontWeight::NORMAL, p.subtle)
                            .flex_1()
                            .min_w_0(),
                    ),
            );
        } else if let Some(quote) = trimmed.strip_prefix("> ") {
            column = column.child(
                paragraph(radio, quote, 13., FontWeight::NORMAL, p.muted)
                    .pl(px(10.))
                    .border_l_2()
                    .border_color(alpha(p.accent, 0.5)),
            );
        } else {
            column = column.child(paragraph(radio, trimmed, 13., FontWeight::NORMAL, p.subtle));
        }
    }
    column
}
