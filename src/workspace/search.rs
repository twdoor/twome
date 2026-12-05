use std::cmp::Reverse;

use ely_core::navigation::fuzzy;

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
