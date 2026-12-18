//! Read-only fuzzy title/path and literal full-text search.

use crate::index::{Document, Index, MAX_DOCUMENT_BYTES};
use crate::labels::Filter;
use crate::query::DocumentFilter;
use crate::workspace::{read_document, Workspace};
use std::{io, path::Path};

const MAX_MATCH_BYTES: usize = 16 * 1024 * 1024;
const MAX_MATCH_ROWS: usize = 100_000;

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

/// Find documents retained by a label filter by best title or path match.
/// `None` means the query was empty after trimming whitespace.
pub fn fuzzy<'a>(index: &'a Index, query: &str, filter: Filter<'_>) -> Option<Vec<&'a Document>> {
    fuzzy_with_metadata(index, query, filter.into())
}

/// Find filtered documents by best title or path match, preferring titles
/// of equal match quality and breaking remaining ties by bytewise path.
/// `None` means the query was empty after trimming whitespace.
pub fn fuzzy_with_metadata<'a>(
    index: &'a Index,
    query: &str,
    filter: DocumentFilter<'_>,
) -> Option<Vec<&'a Document>> {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return None;
    }

    let mut matches: Vec<_> = index
        .documents(Filter::default())
        .filter(|document| filter.matches(document))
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

/// One matching source line, excluding its LF or CRLF terminator.
#[derive(Debug, PartialEq, Eq)]
pub struct LineMatch<'a> {
    /// Portable workspace-relative document path from the index.
    pub path: &'a str,
    /// One-based source line number.
    pub line: usize,
    pub text: String,
}

/// Search current note contents using a label filter.
/// See [`grep_with_metadata`] for match and resource limits.
pub fn grep<'a>(
    workspace: &Workspace,
    index: &'a Index,
    text: &str,
    filter: Filter<'_>,
) -> io::Result<Vec<LineMatch<'a>>> {
    grep_with_metadata(workspace, index, text, filter.into())
}

/// Search the current contents (including frontmatter) of notes selected by
/// applying the filter to the indexed snapshot. Matches are literal and
/// case-sensitive, with one row per matching LF/CRLF line, ordered by path and
/// line number.
///
/// An empty query returns `InvalidInput`. Notes must be readable UTF-8 and at
/// most 8 MiB. Results are limited to 100,000 rows and 16 MiB of combined path
/// and text bytes. A read failure or exceeded limit returns an error without
/// partial results.
pub fn grep_with_metadata<'a>(
    workspace: &Workspace,
    index: &'a Index,
    text: &str,
    filter: DocumentFilter<'_>,
) -> io::Result<Vec<LineMatch<'a>>> {
    grep_rows(workspace, index, text, filter, None)
}

/// Return up to `limit` literal matches in the same order as [`grep`],
/// stopping after the requested prefix. The usual byte limit still applies.
pub fn grep_prefix<'a>(
    workspace: &Workspace,
    index: &'a Index,
    text: &str,
    limit: usize,
) -> io::Result<Vec<LineMatch<'a>>> {
    grep_rows(
        workspace,
        index,
        text,
        DocumentFilter::default(),
        Some(limit),
    )
}

fn grep_rows<'a>(
    workspace: &Workspace,
    index: &'a Index,
    text: &str,
    filter: DocumentFilter<'_>,
    limit: Option<usize>,
) -> io::Result<Vec<LineMatch<'a>>> {
    if text.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "grep text must not be empty",
        ));
    }
    if limit == Some(0) {
        return Ok(Vec::new());
    }
    let root = workspace.open()?;
    let mut matches = Vec::new();
    let mut match_bytes = 0;
    for document in index.documents(Filter::default()) {
        if !filter.matches(document) {
            continue;
        }
        let path = document.path.as_str();
        let bytes = read_document(&root, Path::new(path), MAX_DOCUMENT_BYTES)
            .map_err(|error| io::Error::new(error.kind(), format!("{path}: {error}")))?;
        if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{path}: note exceeds 8 MiB"),
            ));
        }
        let source = std::str::from_utf8(&bytes).map_err(|error| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{path}: note is not valid UTF-8: {error}"),
            )
        })?;
        for (offset, line) in source.lines().enumerate() {
            if !line.contains(text) {
                continue;
            }
            match_bytes += path.len() + line.len();
            if matches.len() == MAX_MATCH_ROWS || match_bytes > MAX_MATCH_BYTES {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "grep results exceed 100,000 rows or 16 MiB of path and text",
                ));
            }
            matches.push(LineMatch {
                path,
                line: offset + 1,
                text: line.to_owned(),
            });
            if limit == Some(matches.len()) {
                return Ok(matches);
            }
        }
    }
    Ok(matches)
}
