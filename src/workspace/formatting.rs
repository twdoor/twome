use std::ops::Range;

use super::Workspace;
use crate::actions::Action;
use gpui::{Context, Window};

struct Edit {
    replace: Range<usize>,
    text: String,
    select: Range<usize>,
}

impl Workspace {
    pub(super) fn format_text(
        &mut self,
        slot: usize,
        action: &Action,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(input) = self.panes[slot].writing_input().cloned() else {
            return;
        };
        if input.read(cx).edits().1 {
            return;
        }
        self.panes[slot].enter = None;
        self.focus_pane(slot, window, cx);
        input.update(cx, |input, cx| {
            let text = input.text();
            let selection = input.selection();
            let edit = match action {
                Action::Quote => lines(text, selection, "> "),
                Action::Bullets => lines(text, selection, "- "),
                Action::Bold => inline(text, selection, "**"),
                Action::Italic => inline(text, selection, "*"),
                Action::Strike => inline(text, selection, "~~"),
                Action::Highlight => inline(text, selection, "=="),
                Action::Code => inline(text, selection, "`"),
                _ => return,
            };
            if !edit.replace.is_empty() || !edit.text.is_empty() {
                input.select(edit.replace, cx);
                input.insert(&edit.text, cx);
            }
            input.select(edit.select, cx);
        });
    }
}

// Markdown emphasis cannot span paragraph boundaries. Keep the whole operation
// in a single input edit, including when a selection covers several blocks.
fn inline(text: &str, mut range: Range<usize>, marker: &str) -> Edit {
    let source = &text[range.clone()];
    let at_start = range.start == 0 || text[..range.start].ends_with('\n');
    if !source.contains('\n') {
        if at_start && !source.trim().is_empty() {
            range.start += block_prefix(source);
        }
        return span(text, range, marker);
    }
    let mut result = String::new();
    let mut fence = None;
    for (index, line) in source.split('\n').enumerate() {
        if index > 0 {
            result.push('\n');
        }
        let trimmed = line.trim();
        let boundary = ["```", "~~~"]
            .into_iter()
            .find(|mark| trimmed.starts_with(mark));
        if fence.is_some() || boundary.is_some() {
            if fence.is_none() {
                fence = boundary;
            } else if boundary == fence {
                fence = None;
            }
            result.push_str(line);
            continue;
        }
        let start = if at_start || index > 0 {
            block_prefix(line)
        } else {
            0
        };
        if line[start..].trim().is_empty() || matches!(trimmed, "***" | "---" | "___") {
            result.push_str(line);
            continue;
        }
        let edit = span(line, start..line.len(), marker);
        result.push_str(&line[..edit.replace.start]);
        result.push_str(&edit.text);
        result.push_str(&line[edit.replace.end..]);
    }
    let text = result.replace("\r\n", "\n");
    Edit {
        select: range.start..range.start + text.len(),
        replace: range,
        text,
    }
}

fn block_prefix(line: &str) -> usize {
    let mut body = line.trim_start();
    while let Some((token, rest)) = body.split_once(' ') {
        let heading =
            token.len() <= 6 && token.starts_with('#') && token.trim_matches('#').is_empty();
        let number = token
            .strip_suffix(['.', ')'])
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|n| n.is_ascii_digit()));
        if !heading && !number && !matches!(token, ">" | "-" | "+" | "*") {
            break;
        }
        body = rest.trim_start();
    }
    line.len() - body.len()
}

fn span(text: &str, mut range: Range<usize>, marker: &str) -> Edit {
    let selected = &text[range.clone()];
    if !selected.trim().is_empty() {
        range.start += selected.len() - selected.trim_start().len();
        range.end -= selected.len() - selected.trim_end().len();
    }
    let before = &text[..range.start];
    let after = &text[range.end..];
    let selected = &text[range.clone()];
    // Inline code needs a fence longer than any run of backticks in its content.
    let fence;
    let marker = if marker == "`" && selected.contains('`') {
        let longest = selected
            .split(|c| c != '`')
            .map(str::len)
            .max()
            .unwrap_or(0);
        let edge = (selected.len() - selected.trim_start_matches('`').len())
            .min(selected.len() - selected.trim_end_matches('`').len());
        let width = if edge > 0 && selected.len() >= 2 * edge {
            edge
        } else {
            longest + 1
        };
        fence = "`".repeat(width);
        &fence
    } else {
        marker
    };
    let width = marker.len();
    // A single star toggles emphasis. Leave a pair intact when combining
    // emphasis with strong text, in either order.
    let marked = |left: &str, right: &str| {
        left.ends_with(marker)
            && right.starts_with(marker)
            && (marker != "*"
                || (left.len() - left.trim_end_matches('*').len()) % 2 == 1
                    && (right.len() - right.trim_start_matches('*').len()) % 2 == 1)
    };
    let (replace, content, start) = if marked(before, after) {
        (
            range.start - width..range.end + width,
            selected,
            range.start - width,
        )
    } else if selected.len() >= 2 * width && marked(selected, selected) {
        (
            range.clone(),
            &selected[width..selected.len() - width],
            range.start,
        )
    } else if range.is_empty()
        && after.starts_with(marker)
        && before
            .rsplit_once(marker)
            .is_some_and(|(_, inside)| !inside.is_empty() && !inside.contains('\n'))
        && (marker != "*" || !after.starts_with("**"))
    {
        // Finish a span started at the caret without inserting another pair.
        let end = range.end + width;
        return Edit {
            replace: range,
            text: String::new(),
            select: end..end,
        };
    } else {
        let start = range.start + width;
        let content = selected.replace("\r\n", "\n");
        return Edit {
            replace: range,
            text: format!("{marker}{content}{marker}"),
            select: start..start + content.len(),
        };
    };
    let text = content.replace("\r\n", "\n");
    Edit {
        replace,
        select: start..start + text.len(),
        text,
    }
}

fn lines(text: &str, selection: Range<usize>, prefix: &str) -> Edit {
    let start = text[..selection.start].rfind('\n').map_or(0, |i| i + 1);
    // A selection ending at the start of the next line excludes that line.
    let end = if !selection.is_empty() && text[..selection.end].ends_with('\n') {
        let last = selection.end - 1;
        if last > start && text[..last].ends_with('\r') {
            last - 1
        } else {
            last
        }
    } else {
        selection.end
            + text[selection.end..]
                .find('\n')
                .unwrap_or(text.len() - selection.end)
    };
    let source = &text[start..end];
    let strip = source
        .split('\n')
        .filter(|line| !line.is_empty())
        .all(|line| line.starts_with(prefix))
        && !source.trim_matches('\n').is_empty();
    let mut result = String::new();
    for (index, line) in source.split('\n').enumerate() {
        if index > 0 {
            result.push('\n');
        }
        if strip {
            result.push_str(line.strip_prefix(prefix).unwrap_or(line));
        } else {
            if !line.is_empty() || source.is_empty() {
                result.push_str(prefix);
            }
            result.push_str(line);
        }
    }
    let text = result.replace("\r\n", "\n");
    let select = if selection.is_empty() {
        let col = selection.start - start;
        let caret = start
            + if strip {
                col.saturating_sub(prefix.len())
            } else {
                col + prefix.len()
            };
        caret..caret
    } else {
        start..start + text.len()
    };
    Edit {
        replace: start..end,
        text,
        select,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(source: &str, edit: Edit) -> (String, Range<usize>) {
        let mut text = source.to_owned();
        text.replace_range(edit.replace, &edit.text);
        assert!(text.get(edit.select.clone()).is_some());
        (text, edit.select)
    }

    #[test]
    fn inline_marks_preserve_selection_and_toggle_in_both_directions() {
        for marker in ["**", "*", "~~", "==", "`"] {
            let text = "  世界  ";
            let (wrapped, selection) = apply(text, inline(text, 0..text.len(), marker));
            assert_eq!(wrapped, format!("  {marker}世界{marker}  "));
            assert_eq!(&wrapped[selection.clone()], "世界");
            for range in [selection, 2..wrapped.len() - 2] {
                assert_eq!(
                    apply(&wrapped, inline(&wrapped, range, marker)),
                    (text.into(), 2..8)
                );
            }
            let (pair, caret) = apply("", inline("", 0..0, marker));
            assert_eq!(
                apply(&pair, inline(&pair, caret, marker)),
                ("".into(), 0..0)
            );
        }
    }

    #[test]
    fn code_with_literal_backticks_round_trips() {
        let text = "a`b";
        let (wrapped, selection) = apply(text, inline(text, 0..3, "`"));
        assert_eq!(wrapped, "``a`b``");
        assert_eq!(
            apply(&wrapped, inline(&wrapped, selection, "`")),
            (text.into(), 0..3)
        );
        assert_eq!(
            apply(&wrapped, inline(&wrapped, 0..wrapped.len(), "`")),
            (text.into(), 0..3)
        );
    }

    #[test]
    fn formatting_a_draft_keeps_paragraphs_and_markdown_structure() {
        let draft = "# Draft\n\nFirst.\n\n***\n\n> - List\n2. Next\n\n~~~\ncode\n~~~\n";
        let (wrapped, selection) = apply(draft, inline(draft, 0..draft.len(), "**"));
        assert_eq!(
            wrapped,
            "# **Draft**\n\n**First.**\n\n***\n\n> - **List**\n2. **Next**\n\n~~~\ncode\n~~~\n"
        );
        assert_eq!(apply(&wrapped, inline(&wrapped, selection, "**")).0, draft);
        let (heading, selection) = apply(draft, inline(draft, 0..7, "*"));
        assert!(heading.starts_with("# *Draft*\n"));
        assert_eq!(apply(&heading, inline(&heading, selection, "*")).0, draft);
    }

    #[test]
    fn line_actions_preserve_empty_lines_and_exclude_the_next_line() {
        let text = "One\n\nTwo\nThree";
        for prefix in ["> ", "- "] {
            let (wrapped, selection) = apply(text, lines(text, 1..9, prefix));
            assert_eq!(wrapped, format!("{prefix}One\n\n{prefix}Two\nThree"));
            assert_eq!(apply(&wrapped, lines(&wrapped, selection, prefix)).0, text);
            let (wrapped, caret) = apply(text, lines(text, 6..6, prefix));
            assert_eq!(caret, 8..8);
            assert_eq!(
                apply(&wrapped, lines(&wrapped, caret, prefix)),
                (text.into(), 6..6)
            );
        }
    }
}
