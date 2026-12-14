//! Read and filter a note's canonical `tags` list.

use crate::metadata::{Metadata, Value};
use std::collections::BTreeSet;

/// Distinct labels and the labels that occurred more than once, both sorted.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Labels<'a> {
    pub tags: Vec<&'a str>,
    pub duplicates: Vec<&'a str>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidTags;

/// Read the canonical field without altering the decoded metadata.
pub fn extract(metadata: &Metadata) -> Result<Labels<'_>, InvalidTags> {
    let Some(value) = metadata.get("tags") else {
        return Ok(Labels::default());
    };
    let Value::Sequence(values) = value else {
        return Err(InvalidTags);
    };
    let mut tags = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for value in values {
        let Value::String(tag) = value else {
            return Err(InvalidTags);
        };
        if tag.is_empty() || tag.trim() != tag {
            return Err(InvalidTags);
        }
        if !tags.insert(tag.as_str()) {
            duplicates.insert(tag.as_str());
        }
    }
    Ok(Labels {
        tags: tags.into_iter().collect(),
        duplicates: duplicates.into_iter().collect(),
    })
}

/// Exact, case-sensitive predicates. An empty filter matches every document.
#[derive(Debug, Default)]
pub struct Filter<'a> {
    pub all: &'a [&'a str],
    pub any: &'a [&'a str],
    pub exclude: &'a [&'a str],
}

impl Filter<'_> {
    pub fn matches(&self, tags: &[impl AsRef<str>]) -> bool {
        let contains = |label: &&str| tags.iter().any(|tag| tag.as_ref() == *label);
        !self.exclude.iter().any(contains)
            && self.all.iter().all(contains)
            && (self.any.is_empty() || self.any.iter().any(contains))
    }
}
