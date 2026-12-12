use std::cmp::Reverse;

use ely_core::navigation::fuzzy;
use gpui::{FocusHandle, ScrollHandle};

// The command panel and document picker share keyboard navigation and scrolling.
pub(super) struct SearchPanel {
    pub(super) focus: FocusHandle,
    pub(super) selected: usize,
    pub(super) has_selection: bool,
    pub(super) scroll: ScrollHandle,
}

impl SearchPanel {
    pub(super) fn new(focus: FocusHandle) -> Self {
        Self {
            focus,
            selected: 0,
            has_selection: false,
            scroll: ScrollHandle::new(),
        }
    }

    pub(super) fn reset(&mut self) {
        self.selected = 0;
        self.scroll.set_offset(Default::default());
    }

    pub(super) fn step(&mut self, count: usize, up: bool) {
        if count > 0 {
            let at = self.selected.min(count - 1);
            let step = if up { count - 1 } else { 1 };
            self.selected = (at + step) % count;
            self.scroll.scroll_to_item(self.selected);
        }
    }
}

// Match both pasted Windows paths and the forward slashes used in vault links.
pub(super) fn file_query(input: &str) -> String {
    crate::vault::portable_path(std::path::Path::new(input.trim())).to_lowercase()
}

// The query is trimmed and lowercased once by the caller.
pub(super) fn match_rank(text: &str, query: &str) -> Option<(u8, Reverse<i32>)> {
    if query.is_empty() {
        return Some((0, Reverse(0)));
    }
    let folded = text.to_lowercase();
    if folded == query {
        Some((0, Reverse(0)))
    } else if folded.starts_with(query) {
        Some((1, Reverse(0)))
    } else if folded.contains(query) {
        Some((2, Reverse(0)))
    } else {
        fuzzy(query, text).map(|fit| (3, Reverse(fit.score)))
    }
}
