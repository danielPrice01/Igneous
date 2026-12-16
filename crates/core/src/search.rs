//! Read-only fuzzy title and portable path search.

use crate::index::{Document, Index};
use crate::labels::Filter;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Quality {
    Subsequence,
    Substring,
    Prefix,
    Exact,
}

fn quality(text: &str, query: &str) -> Option<Quality> {
    let text = text.to_lowercase();
    if text == query {
        Some(Quality::Exact)
    } else if text.starts_with(query) {
        Some(Quality::Prefix)
    } else if text.contains(query) {
        Some(Quality::Substring)
    } else {
        let mut remaining = text.chars();
        query
            .chars()
            .all(|wanted| remaining.by_ref().any(|character| character == wanted))
            .then_some(Quality::Subsequence)
    }
}

/// Find retained documents by best title or path match, preferring titles
/// of equal match quality and breaking remaining ties by bytewise path.
/// `None` means the query was empty after trimming whitespace.
pub fn fuzzy<'a>(index: &'a Index, query: &str, filter: Filter<'_>) -> Option<Vec<&'a Document>> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }

    let mut matches: Vec<_> = index
        .documents(Filter::default())
        .filter(|document| filter.matches(&document.tags))
        .filter_map(|document| {
            // The boolean ranks title above path at the same quality.
            let title = quality(&document.title, &query).map(|quality| (quality, true));
            let path = quality(&document.path, &query).map(|quality| (quality, false));
            Some((title.max(path)?, document))
        })
        .collect();
    matches.sort_unstable_by(|(left, a), (right, b)| {
        right.cmp(left).then_with(|| a.path.cmp(&b.path))
    });
    Some(matches.into_iter().map(|(_, document)| document).collect())
}
