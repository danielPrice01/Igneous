//! Unambiguous Markdown and wiki link destinations for editor completion.

use crate::{
    index::{Document, Index},
    labels::Filter,
    links::{heading_ids, percent_decode},
    search,
    workspace::Workspace,
};
use std::fmt::Write;
use std::io;

const MAX_SUGGESTIONS: usize = 64;

/// A matching document and a source-relative destination usable in both
/// Markdown and wiki links.
pub struct DocumentLink<'a> {
    pub document: &'a Document,
    pub destination: String,
}

/// A heading ID for display and its escaped fragment (without `#`).
pub struct HeadingLink {
    pub id: String,
    pub destination: String,
}

/// The exact linked path and the matching headings in source order.
pub struct HeadingLinks {
    pub path: String,
    pub items: Vec<HeadingLink>,
}

/// Complete anchors in a freshly read local target. An empty target selects
/// the source (a self-link). Returns `None` for an unresolvable document.
pub fn heading_links(
    workspace: &Workspace,
    source: &str,
    target: &str,
    query: &str,
    wiki: bool,
) -> io::Result<Option<HeadingLinks>> {
    let Some(headings) = heading_ids(workspace, source, target, wiki)? else {
        return Ok(None);
    };
    let decoded = percent_decode(query).ok();
    let query = decoded.as_deref().unwrap_or(query).trim().to_lowercase();
    let slug = query.split_whitespace().collect::<Vec<_>>().join("-");
    let items = headings
        .ids
        .into_iter()
        .filter(|id| {
            let id = id.to_lowercase();
            id.contains(&query) || id.contains(&slug)
        })
        .take(MAX_SUGGESTIONS)
        .map(|id| {
            let mut destination = String::new();
            append_encoded(&mut destination, &id, false);
            HeadingLink { id, destination }
        })
        .collect();
    Ok(Some(HeadingLinks {
        path: headings.path,
        items,
    }))
}

/// Complete a partial document destination using fuzzy title/path search.
/// An empty query uses path order. Returns `None` if the source is not indexed.
pub fn document_links<'a>(
    index: &'a Index,
    source: &str,
    query: &str,
) -> Option<Vec<DocumentLink<'a>>> {
    if !index
        .documents(Filter::default())
        .any(|note| note.path == source)
    {
        return None;
    }
    let decoded = percent_decode(query).ok();
    let mut query = decoded.as_deref().unwrap_or(query).trim();
    if let Some(relative) = query.strip_prefix("./") {
        query = relative;
    }
    while let Some(relative) = query.strip_prefix("../") {
        query = relative;
    }
    let directory = source
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory);
    let directory: Vec<_> = directory
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let suggestion = |document: &'a Document| {
        relative_destination(&directory, &document.path).map(|destination| DocumentLink {
            document,
            destination,
        })
    };
    Some(match search::fuzzy(index, query, Filter::default()) {
        Some(matches) => matches
            .into_iter()
            .filter_map(suggestion)
            .take(MAX_SUGGESTIONS)
            .collect(),
        None => index
            .documents(Filter::default())
            .filter_map(suggestion)
            .take(MAX_SUGGESTIONS)
            .collect(),
    })
}

fn relative_destination(directory: &[&str], path: &str) -> Option<String> {
    // The resolver does not accept backslashes inside path components.
    if path.contains('\\') {
        return None;
    }
    let shared = directory
        .iter()
        .zip(path.split('/'))
        .take_while(|(directory, component)| **directory == *component)
        .count();
    // Even a note in the same directory gets an explicit path. This prevents
    // wiki links from resorting to workspace-wide stem matching.
    let parents = directory.len() - shared;
    let mut destination = if parents == 0 {
        "./".into()
    } else {
        "../".repeat(parents)
    };
    let suffix = path.split('/').skip(shared).collect::<Vec<_>>().join("/");
    append_encoded(&mut destination, &suffix, true);
    Some(destination)
}

fn append_encoded(destination: &mut String, text: &str, path: bool) {
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'~')
            || (path && byte == b'/')
        {
            destination.push(char::from(byte));
        } else {
            let _ = write!(destination, "%{byte:02X}");
        }
    }
}
