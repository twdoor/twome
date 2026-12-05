use std::{ops::Range, path::Path, rc::Rc};

use ely_core::{forms::Highlight, theme::ActiveTheme};
use ely_documents::{MarkdownBlock, MarkdownReader, Style, alert, is_toc, markdown_tree, mdast};
use gpui::{App, FontWeight};
use pulldown_cmark::Event;

use crate::vault::{Vault, markdown, reference_label_span, written_links};

pub(super) struct Document {
    pub(super) markdown: Rc<str>,
    pub(super) source_offset: Rc<dyn Fn(usize) -> usize>,
    pub(super) blocks: Vec<Block>,
}

pub(super) struct Block {
    pub(super) span: Range<usize>,
    pub(super) heading: Option<u8>,
    pub(super) nodes: Vec<MarkdownBlock>,
}

impl Document {
    pub(super) fn read(vault: &Vault, path: &Path, source: &str) -> Self {
        let (markdown, source_offset) = vault.reading_markdown_with_offsets(path, source);
        let ast = markdown_tree(&markdown);
        let reader = MarkdownReader::joined(&markdown, &ast);
        let blocks = ast
            .children()
            .into_iter()
            .flatten()
            .map(|node| {
                let position = node.position();
                let start = source_offset(position.start);
                let end = source_offset(position.end);
                let line_start = source[..start].rfind('\n').map_or(0, |before| before + 1);
                let start = if horizontal_space(&source[line_start..start]) {
                    line_start
                } else {
                    start
                };
                let trailing = source[end..]
                    .bytes()
                    .take_while(|byte| matches!(byte, b' ' | b'\t'))
                    .count();
                let mut nodes = Vec::new();
                if let mdast::Node::Blockquote(quote) = node
                    && let Some((kind, parts)) = alert(quote)
                {
                    let mut body = Vec::new();
                    for part in &parts {
                        reader.block(part, &mut body);
                    }
                    nodes.push(MarkdownBlock::Alert { kind, body });
                } else if is_toc(node, &markdown) {
                    nodes.push(MarkdownBlock::Toc(reader.headings.clone()));
                } else {
                    reader.block(node, &mut nodes);
                }
                let heading = match node {
                    mdast::Node::Heading(heading) => Some(heading.depth),
                    _ => None,
                };
                Block {
                    span: start..end + trailing,
                    heading,
                    nodes,
                }
            })
            .collect();

        Self {
            markdown: Rc::from(markdown),
            source_offset: Rc::new(source_offset),
            blocks,
        }
    }

    pub(super) fn active_block(&self, cursor: usize) -> Option<usize> {
        let index = self
            .blocks
            .partition_point(|block| block.span.start <= cursor)
            .checked_sub(1)?;
        (cursor <= self.blocks[index].span.end).then_some(index)
    }
}

impl Block {
    pub(super) fn shows_literal(&self, source: &str) -> bool {
        let raw = &source[self.span.clone()];
        match self.nodes.as_slice() {
            [MarkdownBlock::Paragraph(inline)] => {
                // A soft line ending has the same layout as a space in Markdown.
                // Keep that layout while editing plain prose, including automatic references.
                raw != inline.text && raw.replace("\r\n", " ").replace('\n', " ") != inline.text
            }
            _ => true,
        }
    }
}

fn horizontal_space(line: &str) -> bool {
    line.bytes().all(|byte| matches!(byte, b' ' | b'\t'))
}

/// Source lines between blocks. A line ending the previous block is not an
/// empty paragraph. At EOF the caret can also occupy the final, unfinished line.
pub(super) fn blank_lines(
    source: &str,
    from: usize,
    to: usize,
    previous: bool,
    trailing: bool,
) -> Vec<Range<usize>> {
    let mut lines = Vec::new();
    let mut start = from;
    if previous {
        let Some(newline) = source[from..to].find('\n') else {
            return lines;
        };
        start += newline + 1;
    }
    for line in source[start..to].split_inclusive('\n') {
        let raw = line.trim_end_matches(['\r', '\n']);
        if (line.ends_with('\n') || trailing) && horizontal_space(raw) {
            lines.push(start..start + raw.len());
        }
        start += line.len();
    }
    if trailing && (source.is_empty() || source.ends_with('\n')) {
        lines.push(to..to);
    }
    lines
}

pub(super) fn source_highlights(text: &str, cx: &App) -> Vec<(Range<usize>, Style)> {
    let mut styles: Vec<_> = ely_documents::markdown_highlights(text, cx)
        .into_iter()
        .flat_map(|(range, highlight)| {
            [
                highlight
                    .weight
                    .filter(|weight| *weight == FontWeight::BOLD)
                    .map(|_| Style::Strong),
                highlight.italic.then_some(Style::Emphasis),
                highlight.strike.then_some(Style::Strike),
            ]
            .into_iter()
            .flatten()
            .map(move |style| (range.clone(), style))
        })
        .collect();
    for (event, span) in markdown(text) {
        if matches!(event, Event::Start(pulldown_cmark::Tag::Strong)) && span.len() > 4 {
            styles.push((span.start + 2..span.end - 2, Style::Strong));
        }
    }
    styles
}

pub(super) fn raw_markdown_highlights(text: &str, cx: &App) -> Vec<(Range<usize>, Highlight)> {
    let mut highlights = ely_documents::markdown_highlights(text, cx);
    let link_color = Highlight::new(cx.theme().colors.link);
    highlights.extend(
        written_links(text)
            .into_iter()
            .filter(|link| link.wiki)
            .map(|link| (reference_label_span(text, link.span), link_color)),
    );
    highlights
}

#[cfg(test)]
pub(super) fn scene_breaks(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    markdown(text).filter_map(|(event, span)| {
        matches!(event, Event::Rule).then(|| {
            let end = span.start + text[span.clone()].trim_end_matches(['\r', '\n']).len();
            span.start..end
        })
    })
}
