//! Combined predicates on a document's indexed labels and metadata.

use crate::{index::Document, labels::Filter, metadata::Value};

/// All selected predicates must match. The default matches every document.
#[derive(Debug, Default)]
pub struct DocumentFilter<'a> {
    /// Exact tag predicates with the usual all/any/exclude semantics.
    pub labels: Filter<'a>,
    /// Exact integer value of `year`, if selected.
    pub year: Option<i64>,
    /// Exact, case-sensitive string value of `status`, if selected.
    pub status: Option<&'a str>,
    /// All selected names must occur exactly in the `authors` list, whose
    /// entries must be nonempty strings without surrounding whitespace.
    pub authors: &'a [&'a str],
}

impl<'a> From<Filter<'a>> for DocumentFilter<'a> {
    fn from(labels: Filter<'a>) -> Self {
        Self {
            labels,
            ..Self::default()
        }
    }
}

impl DocumentFilter<'_> {
    /// Test selected fields against the snapshot. Missing or wrongly typed
    /// metadata only affects queries that select that field.
    pub fn matches(&self, doc: &Document) -> bool {
        let value = |field| {
            doc.metadata
                .as_ref()
                .and_then(|metadata| metadata.get(field))
        };
        self.labels.matches(&doc.tags)
            && self.year.is_none_or(
                |year| matches!(value("year"), Some(Value::Integer(actual)) if *actual == year),
            )
            && self.status.is_none_or(
                |status| matches!(value("status"), Some(Value::String(actual)) if actual == status),
            )
            && (self.authors.is_empty() || self.matches_authors(value("authors")))
    }

    fn matches_authors(&self, value: Option<&Value>) -> bool {
        let Some(Value::Sequence(authors)) = value else {
            return false;
        };
        authors.iter().all(
            |value| matches!(value, Value::String(name) if !name.is_empty() && name.trim() == name),
        ) && self.authors.iter().all(|selected| {
            authors
                .iter()
                .any(|value| matches!(value, Value::String(name) if name == selected))
        })
    }
}
