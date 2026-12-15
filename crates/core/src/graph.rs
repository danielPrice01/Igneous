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
    /// All indexed documents in bytewise path order, including isolated notes.
    pub nodes: Vec<&'a Document>,
    /// Distinct explicit edges, ordered by source and then target path.
    pub edges: Vec<Edge<'a>>,
}

impl<'a> Graph<'a> {
    /// Build a read-only graph over an existing snapshot without reopening files.
    pub fn from_index(index: &'a Index) -> Self {
        let nodes: Vec<_> = index.documents(Filter::default()).collect();
        let mut edges = BTreeSet::new();
        for document in &nodes {
            for link in index.links().outgoing(&document.path) {
                if let Ok(target) = &link.target {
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
