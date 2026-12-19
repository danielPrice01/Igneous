//! Read-only candidate groups from explicit note metadata.

use crate::{index::Index, labels::Filter, metadata::Value};
use std::collections::BTreeMap;

/// Notes with matching evidence, ordered by field and then normalized value.
/// Paths in each group follow the index's portable path order.
pub struct Candidates<'a> {
    pub groups: BTreeMap<(&'static str, String), Vec<&'a str>>,
    pub skipped: Vec<&'a str>,
}

/// Group matching fields independently, avoiding pairwise expansion of common titles.
pub fn candidates(index: &Index) -> Candidates<'_> {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let mut skipped = Vec::new();
    for document in index.documents(Filter::default()) {
        let Some(metadata) = &document.metadata else {
            skipped.push(document.path.as_str());
            continue;
        };
        for field in ["doi", "identifier", "title"] {
            let Some(Value::String(text)) = metadata.get(field) else {
                continue;
            };
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let value = match field {
                "doi" => {
                    let Some(doi) = normalize_doi(text) else {
                        continue;
                    };
                    doi
                }
                "title" => text
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase(),
                _ => text.to_lowercase(),
            };
            groups
                .entry((field, value))
                .or_default()
                .push(document.path.as_str());
        }
    }
    groups.retain(|_, paths| paths.len() >= 2);
    Candidates { groups, skipped }
}

fn normalize_doi(text: &str) -> Option<String> {
    let lower = text.to_ascii_lowercase();
    let doi = [
        "doi:",
        "https://doi.org/",
        "http://doi.org/",
        "https://dx.doi.org/",
        "http://dx.doi.org/",
    ]
    .iter()
    .find_map(|prefix| lower.strip_prefix(prefix))
    .unwrap_or(&lower)
    .trim();
    let (registrant, suffix) = doi.strip_prefix("10.")?.split_once('/')?;
    (!registrant.is_empty()
        && registrant.bytes().all(|b| b.is_ascii_digit())
        && !suffix.is_empty()
        && !suffix.chars().any(char::is_whitespace))
    .then(|| doi.to_owned())
}
