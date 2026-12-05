use std::{ops::Range, rc::Rc, sync::Arc};

use ely_core::theme::{ActiveTheme, Palette};
use ely_documents::{Inline, MarkdownBlock, MarkdownRenderer, Style};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, ElementId, FontStyle, FontWeight, HighlightStyle, Hsla,
    InteractiveText, IntoElement, ParentElement, Pixels, Rems, SharedString, StrikethroughStyle,
    Styled, StyledText, TextLayout, UnderlineStyle, Window, canvas, combine_highlights, div, fill,
    point, px, relative, size,
};

use crate::vault::internal_path;

pub(super) fn label_span(text: &str, span: Range<usize>) -> Range<usize> {
    let written = &text[span.clone()];
    if let Some(inner) = written
        .strip_prefix("[[")
        .and_then(|text| text.strip_suffix("]]"))
    {
        let start = inner
            .rsplit_once('|')
            .map_or(2, |(target, _)| 3 + target.len());
        return span.start + start..span.end - 2;
    }
    span
}

pub(super) fn paint_reference(bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    let y = (bounds.bottom() - px(4.)).round();
    let mut x = bounds.left().ceil();
    while x < bounds.right() {
        let dot = Bounds::new(point(x, y), size(px(1.).min(bounds.right() - x), px(1.)));
        window.paint_quad(fill(dot, color));
        x += px(3.);
    }
}

type FollowLink = Rc<dyn Fn(&str, &mut Window, &mut App)>;
type HoverReference =
    Rc<dyn Fn(ElementId, Option<(Range<usize>, &str, gpui::Point<Pixels>)>, &mut App)>;
type PointSource = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(Clone)]
pub(super) struct ReferenceHandlers {
    pub(super) follow: FollowLink,
    pub(super) hover: HoverReference,
    pub(super) point: Option<(Rc<str>, PointSource)>,
}
const REFERENCE_BLOCK: &str = "twome-reference-block";

fn wiki_link(url: &str) -> bool {
    internal_path(url).is_some()
}

/// Use Ely's custom block hook for formatted runs that contain a Twome reference.
/// Surrounding structures, including lists, quotes, and tables, use Ely's layout.
pub(super) fn render_blocks(
    id: SharedString,
    mut blocks: Vec<MarkdownBlock>,
    handlers: ReferenceHandlers,
    cx: &App,
) -> MarkdownRenderer {
    let mut replacements = Vec::new();
    substitute(&mut blocks, &mut replacements, handlers.point.is_some());
    let fallback = handlers.follow.clone();
    let renderer = MarkdownRenderer::blocks(id, Rc::from(blocks))
        .on_link(move |url, window, cx| fallback(url, window, cx));
    if replacements.is_empty() {
        return renderer;
    }
    let theme = cx.theme();
    let colors = theme.colors.clone();
    let body_size = theme.text_size(super::documents::READING_TEXT_SIZE);
    let rule = theme.underline_thickness();
    renderer.code(move |id, language, text| {
        if language.as_deref() == Some(REFERENCE_BLOCK)
            && let Some(block) = text
                .parse::<usize>()
                .ok()
                .and_then(|index| replacements.get(index))
        {
            match block {
                MarkdownBlock::Paragraph(inline) => {
                    formatted_inline(id, inline, None, &handlers, &colors, body_size, rule)
                }
                MarkdownBlock::Heading(level, inline) => formatted_inline(
                    id,
                    inline,
                    Some(*level),
                    &handlers,
                    &colors,
                    body_size,
                    rule,
                ),
                block => native_block(id, block.clone()),
            }
        } else {
            native_block(
                id,
                MarkdownBlock::Code {
                    language: language.map(|name| name.to_string()),
                    text: text.to_string(),
                    from: 0,
                },
            )
        }
    })
}

fn native_block(id: ElementId, block: MarkdownBlock) -> AnyElement {
    MarkdownRenderer::blocks(id, Rc::from([block]))
        .text_size(super::documents::READING_TEXT_SIZE)
        .into_any_element()
}

fn substitute(
    blocks: &mut [MarkdownBlock],
    replacements: &mut Vec<MarkdownBlock>,
    pointable: bool,
) {
    for block in blocks {
        match block {
            MarkdownBlock::Paragraph(inline) | MarkdownBlock::Heading(_, inline)
                if pointable || inline.links.iter().any(|(_, url)| wiki_link(url)) =>
            {
                if inline.styles.iter().any(|(_, style)| *style == Style::Math) {
                    // Keep Ely's formula layout for inline math.
                    for (range, style) in &mut inline.styles {
                        if *style == Style::Link
                            && inline
                                .links
                                .iter()
                                .any(|(link, url)| link == range && wiki_link(url))
                        {
                            *style = Style::Underline;
                        }
                    }
                    continue;
                }
            }
            MarkdownBlock::Code { language, .. }
                if language.as_deref() == Some(REFERENCE_BLOCK) => {}
            MarkdownBlock::Quote(body)
            | MarkdownBlock::Footnote { body, .. }
            | MarkdownBlock::Alert { body, .. } => {
                substitute(body, replacements, pointable);
                continue;
            }
            MarkdownBlock::List { items, .. } => {
                for (_, body) in items {
                    substitute(body, replacements, pointable);
                }
                continue;
            }
            MarkdownBlock::Table { head, rows, .. } => {
                for cell in head.iter_mut().chain(rows.iter_mut().flatten()) {
                    substitute(cell, replacements, pointable);
                }
                continue;
            }
            _ => continue,
        }
        let index = replacements.len();
        replacements.push(std::mem::replace(
            block,
            MarkdownBlock::Code {
                language: Some(REFERENCE_BLOCK.to_owned()),
                text: index.to_string(),
                from: 0,
            },
        ));
    }
}

fn formatted_inline(
    id: ElementId,
    inline: &Inline,
    heading: Option<u8>,
    handlers: &ReferenceHandlers,
    colors: &Palette,
    body_size: Rems,
    rule: Pixels,
) -> AnyElement {
    let references: Vec<_> = inline
        .links
        .iter()
        .filter(|(_, url)| wiki_link(url))
        .map(|(range, _)| range.clone())
        .collect();
    let highlights = inline.styles.iter().filter_map(|(range, style)| {
        let highlight = match style {
            Style::Strong => HighlightStyle {
                font_weight: Some(FontWeight::BOLD),
                ..Default::default()
            },
            Style::Emphasis => HighlightStyle {
                font_style: Some(FontStyle::Italic),
                ..Default::default()
            },
            Style::Strike => HighlightStyle {
                strikethrough: Some(StrikethroughStyle {
                    thickness: rule,
                    color: Some(colors.fg_muted),
                }),
                ..Default::default()
            },
            Style::Code | Style::Math => HighlightStyle {
                background_color: Some(colors.sunken),
                color: Some(colors.fg),
                ..Default::default()
            },
            Style::Link if references.contains(range) => return None,
            Style::Link => HighlightStyle {
                underline: Some(UnderlineStyle {
                    thickness: rule,
                    color: Some(colors.link.opacity(0.4)),
                    wavy: false,
                }),
                color: Some(colors.link),
                ..Default::default()
            },
            Style::Footnote => HighlightStyle {
                color: Some(colors.fg_subtle),
                ..Default::default()
            },
            Style::Underline => HighlightStyle {
                underline: Some(UnderlineStyle {
                    thickness: rule,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Style::Mark => HighlightStyle {
                background_color: Some(colors.warning_subtle),
                ..Default::default()
            },
        };
        Some((range.clone(), highlight))
    });
    let text =
        StyledText::new(inline.text.clone()).with_highlights(combine_highlights(highlights, []));
    let layout = text.layout().clone();
    let (ranges, urls): (Vec<_>, Vec<_>) = inline.links.iter().cloned().unzip();
    let follow = handlers.follow.clone();
    let hover = handlers.hover.clone();
    let leave = hover.clone();
    let hover_layout = layout.clone();
    let hover_links: Vec<_> = inline
        .links
        .iter()
        .filter(|(_, url)| wiki_link(url))
        .cloned()
        .collect();
    let hover_id = id.clone();
    let leave_id = hover_id.clone();
    let color = colors.fg_muted;
    let has_references = !references.is_empty();
    div()
        .id(ElementId::NamedChild(
            Arc::new(id.clone()),
            "references".into(),
        ))
        .when(has_references, |block| {
            block.debug_selector(|| "formatted-reference-block".into())
        })
        .when(heading.is_some() && !has_references, |block| {
            block.debug_selector(|| "markdown-heading-0".into())
        })
        .when_some(handlers.point.clone(), |block, (source, point)| {
            let layout = layout.clone();
            let inline = inline.clone();
            block.on_click(move |event, window, cx| {
                if event.modifiers().modified() {
                    return;
                }
                let at = layout
                    .index_for_position(event.position())
                    .unwrap_or_else(|near| near);
                if inline.links.iter().any(|(range, _)| range.contains(&at)) {
                    return;
                }
                if let Some(offset) = source_offset(&inline, &source, at) {
                    cx.stop_propagation();
                    point(offset, window, cx);
                }
            })
        })
        .on_mouse_move(move |event, _, cx| {
            let target = hover_layout
                .index_for_position(event.position)
                .ok()
                .and_then(|index| hover_links.iter().find(|(range, _)| range.contains(&index)))
                .map(|(range, url)| (range.clone(), url.as_str(), event.position));
            hover(hover_id.clone(), target, cx);
        })
        .on_hover(move |inside, _, cx| {
            if !inside {
                leave(leave_id.clone(), None, cx);
            }
        })
        .relative()
        .text_color(if heading == Some(6) { color } else { colors.fg })
        .when_some(heading, |field, level| {
            field
                .pt_2()
                .text_size(body_size * heading_scale(level))
                .line_height(relative(1.3))
                .font_weight(FontWeight::BOLD)
        })
        .child(
            InteractiveText::new(id, text)
                .on_click(ranges, move |ix, window, cx| follow(&urls[ix], window, cx)),
        )
        .child(
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    paint_formatted_references(&layout, &references, color, window);
                },
            )
            .absolute()
            .inset_0(),
        )
        .into_any_element()
}

fn source_offset(inline: &Inline, source: &str, at: usize) -> Option<usize> {
    let next = inline.sources.partition_point(|(start, ..)| *start <= at);
    let (start, span, _) = inline.sources.get(next.checked_sub(1)?)?;
    let end = inline
        .sources
        .get(next)
        .map_or(inline.text.len(), |(next, ..)| *next);
    let drawn = inline.text.get(*start..end)?;
    let mut written = source.get(span.clone())?;
    let target = at - start;
    if written == drawn {
        return Some(span.start + target.min(written.len()));
    }
    for (index, ch) in drawn.char_indices() {
        let lead = written.chars().next();
        if lead == Some('\\') && written[1..].starts_with(ch) && ch.is_ascii_punctuation() {
            written = &written[1..];
        }
        let at = span.end - written.len();
        if index >= target {
            return Some(at);
        }
        let count = match lead {
            Some('&') if ch != '&' || written.starts_with("&amp;") => {
                written.find(';').map_or(1, |end| end + 1)
            }
            Some('\r') if written.starts_with("\r\n") => 2,
            _ => written.chars().next().map_or(0, char::len_utf8),
        };
        written = &written[count..];
    }
    Some(span.end - written.len())
}

pub(super) fn heading_scale(level: u8) -> f32 {
    match level {
        1 => 2.25,
        2 => 1.75,
        3 => 1.5,
        4 => 1.25,
        _ => 1.0,
    }
}

fn paint_formatted_references(
    layout: &TextLayout,
    ranges: &[Range<usize>],
    color: Hsla,
    window: &mut Window,
) {
    let height = layout.line_height();
    let mut origin = layout.bounds().origin;
    let mut offset = 0;
    for line in layout.line_layouts() {
        let shaped = &line.unwrapped_layout;
        let mut start = 0;
        for end in line
            .wrap_boundaries()
            .iter()
            .map(|wrap| shaped.runs[wrap.run_ix].glyphs[wrap.glyph_ix].index)
            .chain([line.len()])
        {
            let left = shaped.x_for_index(start);
            for range in ranges {
                let from = range.start.max(offset + start);
                let to = range.end.min(offset + end);
                if from < to {
                    let x1 = shaped.x_for_index(from - offset);
                    let x2 = shaped.x_for_index(to - offset);
                    paint_reference(
                        Bounds::new(origin + point(x1 - left, px(0.)), size(x2 - x1, height)),
                        color,
                        window,
                    );
                }
            }
            origin.y += height;
            start = end;
        }
        offset += line.len() + 1;
    }
}
