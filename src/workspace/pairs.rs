use std::ops::Range;

use ely_core::forms::TextInput;
use gpui::{App, Entity, Keystroke};

#[derive(Default)]
pub(super) struct Pairs {
    pending: Vec<Pair>,
    previous: String,
    edits: u64,
}

#[derive(Clone, Copy)]
struct Pair {
    open: usize,
    close: usize,
    opener: u8,
    closer: u8,
    multiline: bool,
}

impl Pairs {
    pub(super) fn changed(&mut self, field: &TextInput) {
        if self.pending.is_empty() {
            return;
        }
        let (edits, composing) = field.edits();
        let before = self.previous.as_bytes();
        let after = field.text().as_bytes();
        if self.edits == edits && before == after {
            return;
        }
        if composing || edits != self.edits + 1 {
            *self = Self::default();
            return;
        }

        // The selection and resulting caret disambiguate edits next to identical
        // delimiters, such as inserting a bracket inside an existing pair.
        let previous_selection = field.edited_from();
        let caret = field.cursor();
        let start = before
            .iter()
            .zip(after)
            .take(previous_selection.start.min(caret))
            .take_while(|(left, right)| left == right)
            .count();
        let tail = before[start..]
            .iter()
            .rev()
            .zip(after[start..].iter().rev())
            .take(
                before
                    .len()
                    .saturating_sub(previous_selection.end)
                    .min(after.len() - caret),
            )
            .take_while(|(left, right)| left == right)
            .count();
        let replaced = start..before.len() - tail;
        let inserted = after.len() - tail - start;
        self.shift(replaced, inserted);
        self.remember(field);
    }

    pub(super) fn key(&mut self, key: &Keystroke, input: &Entity<TextInput>, cx: &mut App) -> bool {
        let field = input.read(cx);
        if field.edits().1
            || key.modifiers.control
            || key.modifiers.platform
            || key.modifiers.function
        {
            return false;
        }
        self.changed(field);
        let selection = field.selection();
        let source = field.text();
        let at = selection.start;
        if key.key == "enter"
            && !key.modifiers.modified()
            && self.pending.iter().any(|pair| {
                pair.multiline
                    && pair.open < at
                    && selection.end <= pair.close
                    && source[pair.open..at].contains('\n')
            })
        {
            self.replace(input, selection, "\n", at + 1..at + 1, cx);
            return true;
        }
        let pending = selection
            .is_empty()
            .then(|| self.pending.iter().position(|pair| pair.close == at))
            .flatten();
        let typed = key.key_char.as_deref().map(str::as_bytes);

        if let Some(index) = pending {
            let pair = self.pending[index];
            if !key.modifiers.modified() {
                if key.key == "backspace" && pair.open + 1 == at {
                    self.replace(input, pair.open..at + 1, "", pair.open..pair.open, cx);
                    return true;
                }
                if key.key == "enter"
                    && let Some((indent, count)) = line_pair(source, pair)
                {
                    if matches!(pair.opener, b'*' | b'_') {
                        self.replace(input, at..at + count, "", at..at, cx);
                        return false;
                    }
                    let line = format!("\n{indent}");
                    let body = at + line.len();
                    self.pending[index].multiline = true;
                    self.replace(input, at..at, &line.repeat(2), body..body, cx);
                    return true;
                }
            }
            if typed == Some(b" ")
                && pair.opener == b'*'
                && pair.open + 1 == at
                && source[..pair.open]
                    .rsplit('\n')
                    .next()
                    .unwrap()
                    .trim_matches([' ', '\t', '>'])
                    .is_empty()
            {
                self.replace(input, at..at + 1, " ", at + 1..at + 1, cx);
                return true;
            }
            if typed == Some(&[pair.closer])
                && !escaped(source, at)
                && !(pair.open + 1 == at && repeatable(pair.opener))
            {
                self.pending.remove(index);
                self.remember(field);
                input.update(cx, |input, cx| input.select(at + 1..at + 1, cx));
                return true;
            }
        }

        let Some(&[opener]) = typed else {
            return false;
        };
        let closer = match opener {
            b'(' => b')',
            b'[' => b']',
            b'{' => b'}',
            b'\'' | b'"' | b'`' | b'$' | b'*' | b'_' | b'~' => opener,
            _ => return false,
        };
        if escaped(source, at)
            || (selection.is_empty() && !can_open(source, at, opener, pending.is_some()))
        {
            return false;
        }

        let selected = &source[selection.clone()];
        let close = selection.end + 1;
        if selected.contains("\r\n") {
            // TextInput normalizes inserted line endings. Insert just the delimiters
            // around existing CRLF text so the selected content stays intact.
            let end = selection.end;
            self.replace(
                input,
                end..end,
                &char::from(closer).to_string(),
                end..end,
                cx,
            );
            self.replace(
                input,
                at..at,
                &char::from(opener).to_string(),
                at + 1..close,
                cx,
            );
        } else {
            let replacement = format!("{}{selected}{}", char::from(opener), char::from(closer));
            self.replace(input, selection, &replacement, at + 1..close, cx);
        }
        self.pending.push(Pair {
            open: at,
            close,
            opener,
            closer,
            multiline: false,
        });
        self.remember(input.read(cx));
        true
    }

    fn replace(
        &mut self,
        input: &Entity<TextInput>,
        replaced: Range<usize>,
        text: &str,
        selection: Range<usize>,
        cx: &mut App,
    ) {
        input.update(cx, |input, cx| {
            input.select(replaced.clone(), cx);
            input.insert(text, cx);
            input.select(selection, cx);
        });
        self.shift(replaced, text.len());
        self.remember(input.read(cx));
    }

    fn shift(&mut self, replaced: Range<usize>, inserted: usize) {
        let moved = |at| {
            if replaced.contains(&at) {
                None
            } else if at >= replaced.end {
                Some(at - replaced.len() + inserted)
            } else {
                Some(at)
            }
        };
        self.pending.retain_mut(|pair| {
            let (Some(open), Some(close)) = (moved(pair.open), moved(pair.close)) else {
                return false;
            };
            pair.open = open;
            pair.close = close;
            true
        });
    }

    fn remember(&mut self, field: &TextInput) {
        let source = field.text().as_bytes();
        self.pending.retain(|pair| {
            source.get(pair.open) == Some(&pair.opener)
                && source.get(pair.close) == Some(&pair.closer)
        });
        self.previous.clear();
        if !self.pending.is_empty() {
            self.previous.push_str(field.text());
            self.edits = field.edits().0;
        }
    }
}

fn escaped(source: &str, at: usize) -> bool {
    source[..at]
        .bytes()
        .rev()
        .take_while(|byte| *byte == b'\\')
        .count()
        % 2
        != 0
}

fn repeatable(opener: u8) -> bool {
    matches!(opener, b'`' | b'$' | b'*' | b'_' | b'~')
}

fn can_open(source: &str, at: usize, opener: u8, inside_pair: bool) -> bool {
    let before = source[..at].chars().next_back();
    let after = source[at..].chars().next();
    (inside_pair || after.is_none_or(|ch| ch.is_whitespace() || ")]}>,.:;!?".contains(ch)))
        && (!matches!(opener, b'\'' | b'"' | b'_') || !before.is_some_and(char::is_alphanumeric))
}

fn line_pair(source: &str, pair: Pair) -> Option<(&str, usize)> {
    let marker = char::from(pair.opener);
    let minimum = match marker {
        '$' => 2,
        '`' | '~' | '*' | '_' => 3,
        _ => return None,
    };
    let line_start = source[..pair.close].rfind('\n').map_or(0, |at| at + 1);
    let line = &source[line_start..pair.close];
    let opening = line.trim_start_matches([' ', '\t']);
    let indent = &line[..line.len() - opening.len()];
    let count = opening
        .bytes()
        .take_while(|byte| *byte == pair.opener)
        .count();
    let info = &opening[count..];
    let tail = source[pair.close..].split(['\r', '\n']).next()?;
    let closing = tail.bytes().take_while(|byte| *byte == pair.closer).count();
    (count >= minimum
        && pair.open < line_start + indent.len() + count
        && (matches!(marker, '`' | '~') || info.trim().is_empty())
        && (marker != '`' || !info.contains('`'))
        && count == closing
        && tail[closing..].trim().is_empty())
    .then_some((indent, count))
}
