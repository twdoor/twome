use std::ops::Range;

use ely_core::{forms::Highlight, theme::ActiveTheme};
use gpui::App;
use pulldown_cmark::{Event, LinkType, Tag};

use crate::vault::markdown;

pub(super) fn highlights(
    text: &str,
    selection: Option<(usize, usize)>,
    cx: &App,
) -> Vec<(Range<usize>, Highlight)> {
    markdown_styles(text, selection, true, cx)
}

pub(super) fn source_highlights(text: &str, cx: &App) -> Vec<(Range<usize>, Highlight)> {
    markdown_styles(text, None, false, cx)
}

fn markdown_styles(
    text: &str,
    selection: Option<(usize, usize)>,
    hide_markers: bool,
    cx: &App,
) -> Vec<(Range<usize>, Highlight)> {
    let mut styles = ely_documents::markdown_highlights(text, cx);
    let colors = &cx.theme().colors;
    let mut hidden = Vec::new();
    let active = selection.map(|(start, end)| {
        let start = text.floor_char_boundary(start.min(text.len()));
        let end = text.floor_char_boundary(end.min(text.len()));
        (
            text[..start].rfind('\n').map_or(0, |offset| offset + 1),
            text[end..]
                .find('\n')
                .map_or(text.len(), |offset| end + offset),
        )
    });
    let mut hide = |span: Range<usize>| {
        if hide_markers
            && !span.is_empty()
            && active.is_none_or(|(start, end)| span.end <= start || span.start > end)
        {
            hidden.push((span, Highlight::new(gpui::transparent_black())));
        }
    };

    for (event, span) in markdown(text) {
        let raw = &text[span.clone()];
        match event {
            Event::Start(Tag::Heading { .. }) => {
                let width = raw.bytes().take_while(|byte| *byte == b'#').count();
                if width > 0 {
                    hide(span.start..span.start + width);
                }
            }
            Event::Start(Tag::BlockQuote(_)) => {
                let mut offset = span.start;
                for line in raw.split_inclusive('\n') {
                    let left = line.len() - line.trim_start_matches(' ').len();
                    if line[left..].starts_with('>') {
                        hide(offset + left..offset + left + 1);
                    }
                    offset += line.len();
                }
            }
            Event::Start(Tag::CodeBlock(pulldown_cmark::CodeBlockKind::Fenced(_))) => {
                let leading = raw.find('\n').unwrap_or(raw.len());
                hide(span.start..span.start + leading);
                let end = raw.trim_end_matches(['\r', '\n']).len();
                let start = raw[..end].rfind('\n').map_or(0, |offset| offset + 1);
                if start > leading
                    && ["```", "~~~"]
                        .into_iter()
                        .any(|fence| raw[start..end].trim_start().starts_with(fence))
                {
                    hide(span.start + start..span.start + end);
                }
            }
            Event::Html(_) | Event::InlineHtml(_)
                if raw.trim_start().starts_with("<!-- twome:") =>
            {
                hide(span.start..span.start + raw.trim_end_matches(['\r', '\n']).len());
            }
            Event::Start(Tag::Strong) => {
                if raw.len() > 4 {
                    styles.push((
                        span.start + 2..span.end - 2,
                        Highlight {
                            weight: Some(gpui::FontWeight::BOLD),
                            ..Highlight::new(colors.fg)
                        },
                    ));
                }
                delimiters(span, raw, 2, &mut hide);
            }
            Event::Start(Tag::Emphasis) => delimiters(span, raw, 1, &mut hide),
            Event::Start(Tag::Strikethrough) => delimiters(
                span,
                raw,
                raw.bytes().take_while(|b| *b == b'~').count(),
                &mut hide,
            ),
            Event::Code(_) => delimiters(
                span,
                raw,
                raw.bytes().take_while(|b| *b == b'`').count(),
                &mut hide,
            ),
            Event::Start(Tag::Link {
                link_type: LinkType::WikiLink { .. },
                ..
            }) => {
                let label = super::references::label_span(text, span.clone());
                hide(span.start..label.start);
                hide(label.end..span.end);
            }
            Event::Start(Tag::Link { .. }) if raw.starts_with('[') => {
                if let Some((label, _)) = raw.split_once("](").or_else(|| raw.split_once("][")) {
                    hide(span.start..span.start + 1);
                    hide(span.start + label.len()..span.end);
                }
            }
            _ => {}
        }
    }
    styles.extend(hidden);
    if hide_markers {
        styles.extend(
            scene_breaks(text).map(|span| (span, Highlight::new(gpui::transparent_black()))),
        );
    }
    styles
}

fn delimiters(span: Range<usize>, raw: &str, width: usize, hide: &mut impl FnMut(Range<usize>)) {
    if width > 0 && raw.len() >= width * 2 {
        hide(span.start..span.start + width);
        hide(span.end - width..span.end);
    }
}

pub(super) fn scene_breaks(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    markdown(text).filter_map(|(event, span)| {
        matches!(event, Event::Rule).then(|| {
            let end = span.start + text[span.clone()].trim_end_matches(['\r', '\n']).len();
            span.start..end
        })
    })
}
