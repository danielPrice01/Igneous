//! Related-document suggestions derived from indexed tags and explicit links.

use crate::{index::Document, metadata::Value};
use std::collections::{BTreeMap, BTreeSet};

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
    Some(
        score_notes(index, source, [2, 1, 1, 0], false)?
            .into_iter()
            .map(|row| row.note)
            .collect(),
    )
}

/// Additional evidence for configurable related-paper suggestions.
pub struct Evidence<'a> {
    pub note: Related<'a>,
    pub broad_tags: Vec<&'a str>,
    pub shared_references: Vec<&'a str>,
}

fn references(doc: &Document) -> BTreeSet<&str> {
    let Some(Value::Sequence(values)) = doc.metadata.as_ref().and_then(|m| m.get("references"))
    else {
        return BTreeSet::new();
    };
    values
        .iter()
        .filter_map(|v| match v {
            Value::String(s) if !s.trim().is_empty() => Some(s.trim()),
            _ => None,
        })
        .collect()
}

/// Score each link direction, specific tag, broad tag and shared reference.
/// Broad tags occur in more than half of the indexed documents.
pub fn weighted<'a>(index: &'a Index, source: &str, weights: [u8; 4]) -> Option<Vec<Evidence<'a>>> {
    score_notes(index, source, weights, true)
}

fn score_notes<'a>(
    index: &'a Index,
    source: &str,
    weights: [u8; 4],
    classify: bool,
) -> Option<Vec<Evidence<'a>>> {
    let [link, specific, broad, citation] = weights.map(usize::from);
    let documents = || index.documents(Filter::default());
    let source_document = documents().find(|document| document.path == source)?;
    let mut counts = BTreeMap::new();
    let total = documents().count();
    if classify {
        for doc in documents() {
            for tag in &doc.tags {
                *counts.entry(tag.as_str()).or_insert(0usize) += 1;
            }
        }
    }
    let refs = if classify {
        references(source_document)
    } else {
        BTreeSet::new()
    };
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
        let broad_tags: Vec<_> = shared_tags
            .iter()
            .copied()
            .filter(|tag| counts.get(tag).copied().unwrap_or(0) > total / 2)
            .collect();
        let shared_references = if refs.is_empty() {
            Vec::new()
        } else {
            refs.intersection(&references(document))
                .copied()
                .collect::<Vec<_>>()
        };
        let score = link * (usize::from(outgoing) + usize::from(incoming))
            + specific * (shared_tags.len() - broad_tags.len())
            + broad * broad_tags.len()
            + citation * shared_references.len();
        if score > 0 {
            ranked.push(Evidence {
                broad_tags,
                shared_references,
                note: Related {
                    path,
                    score,
                    shared_tags,
                    outgoing,
                    incoming,
                },
            });
        }
    }
    ranked.sort_unstable_by(|a, b| {
        b.note
            .score
            .cmp(&a.note.score)
            .then_with(|| a.note.path.cmp(b.note.path))
    });
    Some(ranked)
}
