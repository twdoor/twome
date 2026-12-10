use std::{ops::Range, rc::Rc};

use ely_documents::{markdown_tree, mdast::Node};
use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};

pub(super) struct Syntax {
    markdown: String,
    pub(super) headings: Vec<(usize, String)>,
    offsets: Vec<(Range<usize>, Range<usize>)>,
}

impl Syntax {
    pub(super) fn read(source: &str) -> Self {
        if !source.contains(['=', '~', '^', ':', '{']) {
            return Self {
                markdown: source.into(),
                offsets: Vec::new(),
                headings: Vec::new(),
            };
        }
        let mut formulas = Vec::new();
        if source.contains(r"\(") || source.contains(r"\[") {
            formula_spans(&markdown_tree(source), &mut formulas);
        }
        let in_formula = |at| {
            let next = formulas.partition_point(|span| span.start <= at);
            next > 0 && formulas[next - 1].contains(&at)
        };
        let options = Options::ENABLE_TABLES
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_MATH
            | Options::ENABLE_HEADING_ATTRIBUTES
            | Options::ENABLE_DEFINITION_LIST
            | Options::ENABLE_SUBSCRIPT
            | Options::ENABLE_SUPERSCRIPT;
        let mut edits = Vec::new();
        let mut headings = Vec::new();
        let mut delimiters = Delimiters::default();
        let mut code = false;
        let mut previous_definition_end = None;
        for (event, span) in Parser::new_ext(source, options).into_offset_iter() {
            match event {
                Event::Start(Tag::Heading { id: Some(id), .. }) if !in_formula(span.start) => {
                    let written = &source[span.clone()];
                    if let Some(attributes) = heading_attributes(written, &id) {
                        let range = span.start + attributes.start..span.start + attributes.end;
                        edits.push((range, "<!---->".into()));
                        headings.push((span.start, id.into_string()));
                    }
                }
                Event::Start(Tag::DefinitionListTitle) if !in_formula(span.start) => {
                    previous_definition_end = None;
                    let end = span.start + source[span.clone()].trim_end().len();
                    edits.push((span.start..span.start, "<strong>".into()));
                    edits.push((end..end, "</strong>".into()));
                }
                Event::Start(Tag::DefinitionListDefinition) if !in_formula(span.start) => {
                    definition(source, span, previous_definition_end, &mut edits);
                }
                Event::End(TagEnd::DefinitionListDefinition) => {
                    previous_definition_end = Some(span.end);
                    delimiters.leave(TagEnd::DefinitionListDefinition);
                }
                Event::Start(Tag::CodeBlock(_)) => {
                    code = true;
                    delimiters.enter(TagEnd::CodeBlock);
                }
                Event::End(TagEnd::CodeBlock) => code = false,
                Event::Start(tag @ (Tag::Subscript | Tag::Superscript))
                    if !in_formula(span.start) =>
                {
                    let written = &source[span.clone()];
                    script(
                        &written[1..written.len() - 1],
                        span,
                        written.as_bytes()[0],
                        &mut edits,
                    );
                    delimiters.enter(tag.to_end());
                }
                Event::Text(_) if !code => delimiters.read(source, span, in_formula, &mut edits),
                Event::Start(tag) => delimiters.enter(tag.to_end()),
                Event::End(tag) => delimiters.leave(tag),
                _ => {}
            }
        }

        edits.sort_by_key(|(range, _)| (range.start, range.end));
        let mut markdown = String::with_capacity(source.len());
        let mut offsets = Vec::new();
        let mut cursor = 0;
        for (input, replacement) in edits {
            if input.start < cursor {
                continue;
            }
            markdown.push_str(&source[cursor..input.start]);
            let start = markdown.len();
            markdown.push_str(&replacement);
            cursor = input.end;
            offsets.push((start..markdown.len(), input));
        }
        markdown.push_str(&source[cursor..]);
        Self {
            markdown,
            offsets,
            headings,
        }
    }

    pub(super) fn finish(self) -> (Rc<str>, impl Fn(usize) -> usize) {
        let offsets = self.offsets;
        (Rc::from(self.markdown), move |at| {
            let next = offsets.partition_point(|(output, _)| output.start <= at);
            let Some((output, input)) = next.checked_sub(1).map(|i| &offsets[i]) else {
                return at;
            };
            if at < output.end {
                input.start + (at - output.start).min(input.len())
            } else {
                input.end + at - output.end
            }
        })
    }
}

fn formula_spans(node: &Node, spans: &mut Vec<Range<usize>>) {
    if matches!(node, Node::InlineMath(_) | Node::Math(_)) {
        spans.push(node.position().clone());
    }
    for child in node.children().into_iter().flatten() {
        formula_spans(child, spans);
    }
}

fn heading_attributes(written: &str, id: &str) -> Option<Range<usize>> {
    let mut at = 0;
    for line in written.split_inclusive('\n') {
        let content = line.trim_end();
        if let Some(inside) = content.strip_suffix('}')
            && let Some(start) = inside.rfind('{')
            && inside[start + 1..]
                .split_ascii_whitespace()
                .any(|attr| attr.strip_prefix('#') == Some(id))
        {
            return Some(at + start..at + content.len());
        }
        at += line.len();
    }
    None
}

type Edits = Vec<(Range<usize>, String)>;

// Use ordinary Markdown blocks so definitions can contain links, lists, and paragraphs.
fn definition(source: &str, span: Range<usize>, previous_end: Option<usize>, edits: &mut Edits) {
    let body = &source[span.clone()];
    let spaces = body[1..]
        .bytes()
        .take_while(|byte| matches!(byte, b' ' | b'\t'))
        .count();
    // Five spaces after the colon start indented code under the definition.
    let indent = 1 + if spaces >= 5 { 1 } else { spaces };
    edits.push((span.start..span.start + indent, "> ".into()));

    let line_start = source[..span.start].rfind('\n').map_or(0, |at| at + 1);
    let prefix = &source[line_start..span.start];
    if previous_end == Some(line_start) {
        edits.push((span.start..span.start, format!(">\n{prefix}")));
    }
    let mut at = span.start;
    let mut lines = body.trim_end().split_inclusive('\n');
    at += lines.next().map_or(0, str::len);
    for line in lines {
        let rest = line.strip_prefix(prefix);
        if let Some(rest) = rest
            && let Some(spaces) = rest.get(..indent)
            && spaces.bytes().all(|byte| matches!(byte, b' ' | b'\t'))
        {
            let start = at + prefix.len();
            edits.push((start..start + indent, "> ".into()));
        } else if rest.is_some_and(|rest| rest.trim().is_empty())
            || (line.trim().is_empty() && prefix.trim().is_empty())
        {
            let start = at + line.len() - line.trim_end_matches(['\r', '\n']).len();
            edits.push((at..start, format!("{prefix}>")));
        }
        at += line.len();
    }
}

#[derive(Default)]
struct Delimiters {
    depth: usize,
    highlight: Option<(usize, usize)>,
    subscript: Option<(usize, usize)>,
    superscript: Option<(usize, usize)>,
}

impl Delimiters {
    fn enter(&mut self, tag: TagEnd) {
        if inline_container(tag) {
            self.depth += 1;
        } else {
            *self = Self::default();
        }
    }

    fn leave(&mut self, tag: TagEnd) {
        if inline_container(tag) {
            for pending in [
                &mut self.highlight,
                &mut self.subscript,
                &mut self.superscript,
            ] {
                if pending.is_some_and(|(_, depth)| depth >= self.depth) {
                    *pending = None;
                }
            }
            self.depth = self.depth.saturating_sub(1);
        } else {
            *self = Self::default();
        }
    }

    fn read(
        &mut self,
        source: &str,
        span: Range<usize>,
        in_formula: impl Fn(usize) -> bool,
        edits: &mut Edits,
    ) {
        let bytes = source.as_bytes();
        for at in span.clone() {
            let marker = bytes[at];
            let (pending, width) = match marker {
                b'=' if bytes.get(at + 1) == Some(&b'=') => (&mut self.highlight, 2),
                b'~' => (&mut self.subscript, 1),
                b'^' => (&mut self.superscript, 1),
                _ => continue,
            };
            let end = at + width;
            if end > span.end
                || in_formula(at)
                || at
                    .checked_sub(1)
                    .is_some_and(|before| bytes[before] == marker)
                || bytes.get(end) == Some(&marker)
                || source[..at]
                    .bytes()
                    .rev()
                    .take_while(|byte| *byte == b'\\')
                    .count()
                    % 2
                    == 1
            {
                continue;
            }
            if let Some((open, depth)) = *pending
                && depth == self.depth
            {
                let body = &source[open + width..at];
                if !body.is_empty() && !body.ends_with(char::is_whitespace) {
                    match marker {
                        b'=' => {
                            edits.push((open..open + width, "<mark>".into()));
                            edits.push((at..end, "</mark>".into()));
                        }
                        _ => {
                            if !body.contains(char::is_whitespace) {
                                script(body, open..end, marker, edits);
                            }
                        }
                    }
                    *pending = None;
                    continue;
                }
            }
            if !source[end..].starts_with(char::is_whitespace) {
                *pending = Some((at, self.depth));
            }
        }
    }
}

fn inline_container(tag: TagEnd) -> bool {
    matches!(
        tag,
        TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image
            | TagEnd::Subscript
            | TagEnd::Superscript
    )
}

fn script(body: &str, span: Range<usize>, marker: u8, edits: &mut Edits) {
    let (plain, raised) = match marker {
        b'~' => (
            "0123456789+-=()aeoxhklmnpstijruv",
            "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑₒₓₕₖₗₘₙₚₛₜᵢⱼᵣᵤᵥ",
        ),
        _ => (
            "0123456789+-=()abcdefghijklmnoprstuvwxyzABDEGHIJKLMNOPRTUVW",
            "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ᵃᵇᶜᵈᵉᶠᵍʰⁱʲᵏˡᵐⁿᵒᵖʳˢᵗᵘᵛʷˣʸᶻᴬᴮᴰᴱᴳᴴᴵᴶᴷᴸᴹᴺᴼᴾᴿᵀᵁⱽᵂ",
        ),
    };
    if let Some(glyphs) = body
        .chars()
        .map(|ch| raised.chars().nth(plain.find(ch)?))
        .collect::<Option<Vec<_>>>()
    {
        edits.push((span.start..span.start + 1, String::new()));
        for ((at, original), glyph) in body.char_indices().zip(glyphs) {
            let start = span.start + 1 + at;
            edits.push((start..start + original.len_utf8(), glyph.to_string()));
        }
        edits.push((span.end - 1..span.end, String::new()));
    } else if body
        .chars()
        .all(|ch| ch.is_alphanumeric() || "+-=().,".contains(ch))
    {
        // Unicode has no subscript or superscript equivalent for every character.
        // Use the existing inline formula renderer for those scripts.
        let script = if marker == b'~' { '_' } else { '^' };
        edits.push((span, format!(r"\({{}}{script}{{\text{{{body}}}}}\)")));
    }
}
