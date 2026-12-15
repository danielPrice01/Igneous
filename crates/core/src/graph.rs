//! Global document graph derived from a workspace snapshot.

use std::collections::BTreeSet;

use crate::index::{Document, Index};
use crate::labels::Filter;

/// A directed, resolved document pair. Links to different headings of the
/// same target document contribute the same edge.
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Edge<'a> {
    pub from: &'a str,
    pub to: &'a str,
}

#[derive(Debug, Default)]
pub struct Graph<'a> {
    /// Retained documents in bytewise path order, including isolated notes.
    pub nodes: Vec<&'a Document>,
    /// Distinct explicit edges, ordered by source and then target path.
    pub edges: Vec<Edge<'a>>,
}

impl<'a> Graph<'a> {
    /// Build a read-only graph over an existing snapshot without reopening files.
    pub fn from_index(index: &'a Index) -> Self {
        Self::filtered(index, Filter::default())
    }

    /// Keep matching nodes and only the resolved edges between them.
    pub fn filtered(index: &'a Index, filter: Filter<'_>) -> Self {
        let nodes: Vec<_> = index
            .documents(Filter::default())
            .filter(|document| filter.matches(&document.tags))
            .collect();
        let mut edges = BTreeSet::new();
        for document in &nodes {
            for link in index.links().outgoing(&document.path) {
                if let Ok(target) = &link.target {
                    if nodes
                        .binary_search_by_key(&target.path.as_str(), |document| {
                            document.path.as_str()
                        })
                        .is_err()
                    {
                        continue;
                    }
                    edges.insert(Edge {
                        from: &document.path,
                        to: &target.path,
                    });
                }
            }
        }
        Self {
            nodes,
            edges: edges.into_iter().collect(),
        }
    }
}
