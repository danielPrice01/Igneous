//! Related-document suggestions derived from indexed tags and explicit links.

use std::collections::BTreeSet;

use crate::index::Index;
use crate::labels::Filter;

/// A suggested document and the evidence for its rank relative to the source.
#[derive(Debug, PartialEq, Eq)]
pub struct Related<'a> {
    pub path: &'a str,
    pub score: usize,
    /// Distinct exact tags in ascending bytewise order.
    pub shared_tags: Vec<&'a str>,
    /// The source links to this document.
    pub outgoing: bool,
    /// This document links to the source.
    pub incoming: bool,
}

/// Rank other documents by two points per resolved link direction and one
/// point per shared exact tag. Results descend by score, with ties in ascending
/// bytewise path order. Suggestions do not add edges to the document graph.
///
/// Return `None` if `source` is not an exact indexed portable path, or an empty
/// list if no other document shares a tag or has a resolved link in either direction.
pub fn rank<'a>(index: &'a Index, source: &str) -> Option<Vec<Related<'a>>> {
    let documents = || index.documents(Filter::default());
    let source_document = documents().find(|document| document.path == source)?;
    let links = index.links();
    let outgoing: BTreeSet<_> = links
        .outgoing(source)
        .iter()
        .filter_map(|link| link.target.as_ref().ok())
        .map(|target| target.path.as_str())
        .collect();
    let backlinks = links.backlinks(source);

    let mut ranked = Vec::new();
    for document in documents().filter(|document| document.path != source) {
        let path = document.path.as_str();
        let outgoing = outgoing.contains(path);
        // Links builds its backlink lists in bytewise path order.
        let incoming = backlinks.binary_search(&document.path).is_ok();
        // Indexed tags are already sorted and deduplicated.
        let shared_tags: Vec<_> = document
            .tags
            .iter()
            .filter(|tag| source_document.tags.binary_search(tag).is_ok())
            .map(String::as_str)
            .collect();
        let score = 2 * (usize::from(outgoing) + usize::from(incoming)) + shared_tags.len();
        if score > 0 {
            ranked.push(Related {
                path,
                score,
                shared_tags,
                outgoing,
                incoming,
            });
        }
    }
    ranked.sort_unstable_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(b.path)));
    Some(ranked)
}
