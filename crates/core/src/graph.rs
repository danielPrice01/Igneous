//! Global and local document graphs derived from a workspace snapshot.

use std::collections::{BTreeMap, BTreeSet};

use crate::index::{Document, Index};
use crate::labels::Filter;

/// A directed, resolved document pair. Links to different headings of the
/// same target document contribute the same edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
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

    /// Group retained nodes by primary label, with unlabeled notes first.
    /// Labels and paths within each group are ordered bytewise.
    pub fn groups(&self) -> BTreeMap<Option<&'a str>, Vec<&'a Document>> {
        let mut groups: BTreeMap<_, Vec<_>> = BTreeMap::new();
        for &document in &self.nodes {
            groups
                .entry(document.primary_label())
                .or_default()
                .push(document);
        }
        for members in groups.values_mut() {
            members.sort_by_key(|document| document.path.as_str());
        }
        groups
    }

    /// Keep the center and its incoming and outgoing one-hop neighbors in the
    /// filtered graph, along with all explicit edges between retained nodes.
    /// Return `None` unless `center` exactly matches a retained portable path.
    pub fn local(index: &'a Index, center: &str, filter: Filter<'_>) -> Option<Graph<'a>> {
        Self::filtered(index, filter).one_hop(center)
    }

    /// Focus an already filtered graph on a retained note, keeping directed
    /// edges among the center and its incoming and outgoing neighbors.
    pub fn one_hop(&self, center: &str) -> Option<Self> {
        self.neighborhood(center, 1, usize::MAX)
    }

    /// Notes with no resolved edge to or from another node in this graph.
    /// Self-links remain visible in the resulting subgraph.
    pub fn orphans(&self) -> Self {
        let linked: BTreeSet<_> = self
            .edges
            .iter()
            .filter(|edge| edge.from != edge.to)
            .flat_map(|edge| [edge.from, edge.to])
            .collect();
        self.subset(|note| !linked.contains(note.path.as_str()))
    }

    /// Expand both directions by distance, breaking ties by path. The center
    /// counts toward the limit. A missing center or zero capacity returns None.
    pub fn neighborhood(&self, center: &str, depth: usize, limit: usize) -> Option<Self> {
        if limit == 0 || !self.nodes.iter().any(|document| document.path == center) {
            return None;
        }
        let mut adjacency: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for edge in &self.edges {
            adjacency.entry(edge.from).or_default().push(edge.to);
            adjacency.entry(edge.to).or_default().push(edge.from);
        }
        let mut paths = BTreeSet::from([center]);
        let mut frontier = vec![center];
        for _ in 0..depth {
            if frontier.is_empty() || paths.len() == limit {
                break;
            }
            let mut next = BTreeSet::new();
            for node in frontier {
                if let Some(neighbors) = adjacency.get(node) {
                    next.extend(
                        neighbors
                            .iter()
                            .copied()
                            .filter(|path| !paths.contains(path)),
                    );
                }
            }
            frontier = next.into_iter().take(limit - paths.len()).collect();
            paths.extend(frontier.iter().copied());
        }
        Some(self.subset(|document| paths.contains(document.path.as_str())))
    }

    /// Keep matching nodes and only existing edges with two retained endpoints.
    /// Preserve the current node and edge order.
    pub fn subset(&self, matches: impl Fn(&Document) -> bool) -> Self {
        let nodes: Vec<_> = self
            .nodes
            .iter()
            .copied()
            .filter(|note| matches(note))
            .collect();
        let paths: BTreeSet<_> = nodes
            .iter()
            .map(|document| document.path.as_str())
            .collect();
        let edges = self
            .edges
            .iter()
            .copied()
            .filter(|edge| paths.contains(edge.from) && paths.contains(edge.to))
            .collect();
        Self { nodes, edges }
    }
}
