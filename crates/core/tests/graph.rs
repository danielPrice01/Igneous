use igneous_core::{
    graph::{Edge, Graph},
    index::Index,
    labels::Filter,
    workspace::Workspace,
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "igneous graph {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn index(&self) -> Index {
        let workspace = Workspace::resolve(&self.0, Some(&self.0), None).unwrap();
        Index::build(&workspace, &[]).unwrap()
    }
}

#[test]
fn filters_keep_only_matching_nodes_and_edges_between_them() {
    let fixture = Fixture::new();
    for (name, source) in [
        (
            "a.md",
            "---\ntags: [paper, systems]\n---\n[b](b.md) [c](c.md) [self](a.md)",
        ),
        (
            "b.md",
            "---\ntags: [paper, systems, archived]\n---\n[a](a.md)",
        ),
        ("c.md", "---\ntags: [paper, architecture]\n---\n[a](a.md)"),
        ("d.md", "---\ntags: [paper, Systems]\n---\n[c](c.md)"),
        ("e.md", "---\ntags: [paper, systems]\n---\n# Isolated"),
        ("f.md", "# Untagged"),
    ] {
        fs::write(fixture.0.join(name), source).unwrap();
    }
    let index = fixture.index();
    let filtered = Graph::filtered(
        &index,
        Filter {
            all: &["paper"],
            any: &["systems", "architecture"],
            exclude: &["archived"],
        },
    );
    let paths: Vec<_> = filtered
        .nodes
        .iter()
        .map(|node| node.path.as_str())
        .collect();
    assert_eq!(paths, ["a.md", "c.md", "e.md"]);
    let groups: Vec<_> = filtered
        .groups()
        .into_iter()
        .map(|(label, notes)| {
            let paths: Vec<_> = notes.iter().map(|note| note.path.as_str()).collect();
            (label, paths)
        })
        .collect();
    assert_eq!(
        groups,
        [
            (Some("architecture"), vec!["c.md"]),
            (Some("paper"), vec!["a.md", "e.md"]),
        ]
    );
    assert_eq!(
        filtered.edges,
        [
            Edge {
                from: "a.md",
                to: "a.md"
            },
            Edge {
                from: "a.md",
                to: "c.md"
            },
            Edge {
                from: "c.md",
                to: "a.md"
            },
        ]
    );

    let none = Graph::filtered(
        &index,
        Filter {
            all: &["missing"],
            ..Filter::default()
        },
    );
    assert!(none.nodes.is_empty() && none.edges.is_empty());
    assert!(none.groups().is_empty());
    let cleared = Graph::filtered(&index, Filter::default());
    assert_eq!(cleared.nodes.len(), 6);
    assert_eq!(cleared.edges, Graph::from_index(&index).edges);
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn groups_by_exact_primary_label_and_sorts_members_without_reordering_the_graph() {
    let fixture = Fixture::new();
    for (name, source) in [
        ("風.md", "---\ntags: [systems, Systems]\n---\n# Isolated"),
        ("z.md", "---\ntags: [風]\n---\n# Unicode label"),
        (
            "a.md",
            "---\ntags: [systems, Systems, Systems]\n---\n[b](b.md)",
        ),
        ("b.md", "# Untagged\n\n[a](a.md)"),
        ("c.md", "---\ntags: [systems]\n---\n# Lowercase label"),
    ] {
        fs::write(fixture.0.join(name), source).unwrap();
    }
    let index = fixture.index();
    let mut graph = Graph::from_index(&index);
    assert_eq!(graph.nodes[0].primary_label(), Some("Systems"));
    assert_eq!(graph.nodes[1].primary_label(), None);

    graph.nodes.reverse();
    graph.edges.reverse();
    let reordered_nodes = graph.nodes.clone();
    let groups: Vec<_> = graph
        .groups()
        .into_iter()
        .map(|(label, notes)| {
            let paths: Vec<_> = notes.iter().map(|note| note.path.as_str()).collect();
            (label, paths)
        })
        .collect();
    assert_eq!(
        groups,
        [
            (None, vec!["b.md"]),
            (Some("Systems"), vec!["a.md", "風.md"]),
            (Some("systems"), vec!["c.md"]),
            (Some("風"), vec!["z.md"]),
        ]
    );
    assert_eq!(graph.nodes, reordered_nodes);
    assert_eq!(
        graph.edges,
        [
            Edge {
                from: "b.md",
                to: "a.md",
            },
            Edge {
                from: "a.md",
                to: "b.md",
            },
        ]
    );
}

#[test]
fn scoped_graph_projects_the_original_snapshot_without_reintroducing_edges() {
    let fixture = Fixture::new();
    for (name, source) in [
        ("a.md", "---\ntags: [paper]\n---\n[b](b.md) [c](c.md)"),
        ("b.md", "---\ntags: [paper]\n---\n[a](a.md) [c](c.md)"),
        ("c.md", "---\ntags: [paper, archived]\n---\n[d](d.md)"),
        (
            "d.md",
            "---\ntags: [paper]\n---\n# Isolated after filtering",
        ),
    ] {
        fs::write(fixture.0.join(name), source).unwrap();
    }
    let index = fixture.index();
    let graph = Graph::filtered(
        &index,
        Filter {
            exclude: &["archived"],
            ..Filter::default()
        },
    );
    let local = graph.one_hop("a.md").unwrap();
    assert_eq!(
        local
            .nodes
            .iter()
            .map(|node| node.path.as_str())
            .collect::<Vec<_>>(),
        ["a.md", "b.md"]
    );
    assert_eq!(
        local.edges,
        [
            Edge {
                from: "a.md",
                to: "b.md"
            },
            Edge {
                from: "b.md",
                to: "a.md"
            }
        ]
    );
    assert!(graph.one_hop("c.md").is_none());
    let focused = graph.subset(|document| document.path == "d.md");
    assert_eq!(focused.nodes.len(), 1);
    assert!(focused.edges.is_empty());
    assert!(graph.subset(|_| false).nodes.is_empty());
    assert_eq!(graph.nodes.len(), 3);
}

#[test]
fn builds_an_empty_graph_from_an_empty_workspace() {
    let index = Fixture::new().index();
    let graph = Graph::from_index(&index);
    assert!(graph.nodes.is_empty());
    assert!(graph.edges.is_empty());
    assert!(graph.groups().is_empty());
}

#[test]
fn keeps_isolated_notes_and_only_resolved_directed_edges() {
    let fixture = Fixture::new();
    let notes = [
        ("風.md", "---\ntags: [shared]\n---\n# Isolated"),
        ("b.md", "# Target\n\n[back](a.md)"),
        (
            "a.md",
            "---\ntags: [shared]\n---\n# A\n\n[go](b.md) [same](b.md#target) [self](#a) [missing](absent.md) [bad heading](風.md#missing)",
        ),
    ];
    for (name, source) in notes {
        fs::write(fixture.0.join(name), source).unwrap();
    }

    let index = fixture.index();
    let graph = Graph::from_index(&index);
    let paths: Vec<_> = graph.nodes.iter().map(|node| node.path.as_str()).collect();
    assert_eq!(paths, ["a.md", "b.md", "風.md"]);
    assert_eq!(
        graph.edges,
        [
            Edge {
                from: "a.md",
                to: "a.md"
            },
            Edge {
                from: "a.md",
                to: "b.md"
            },
            Edge {
                from: "b.md",
                to: "a.md"
            },
        ]
    );
    for (name, source) in notes {
        assert_eq!(fs::read(fixture.0.join(name)).unwrap(), source.as_bytes());
    }
}

#[test]
fn local_graph_keeps_both_directions_and_all_edges_within_one_hop() {
    let fixture = Fixture::new();
    for (name, source) in [
        ("second.md", "[incoming](incoming.md)"),
        (
            "outgoing.md",
            "# Target\n\n[incoming](incoming.md) [second](second.md)",
        ),
        ("incoming.md", "[center](center.md)"),
        (
            "excluded.md",
            "---\ntags: [archived]\n---\n[center](center.md)",
        ),
        (
            "center.md",
            "[outgoing](outgoing.md) [heading](outgoing.md#target) \
             [reciprocal](reciprocal.md) [excluded](excluded.md) [missing](missing.md)",
        ),
        ("reciprocal.md", "[center](center.md) [self](reciprocal.md)"),
    ] {
        fs::write(fixture.0.join(name), source).unwrap();
    }

    let index = fixture.index();
    let graph = Graph::local(
        &index,
        "center.md",
        Filter {
            exclude: &["archived"],
            ..Filter::default()
        },
    )
    .unwrap();
    let paths: Vec<_> = graph.nodes.iter().map(|node| node.path.as_str()).collect();
    assert_eq!(
        paths,
        ["center.md", "incoming.md", "outgoing.md", "reciprocal.md"]
    );
    let edges: Vec<_> = graph
        .edges
        .iter()
        .map(|edge| (edge.from, edge.to))
        .collect();
    assert_eq!(
        edges,
        [
            ("center.md", "outgoing.md"),
            ("center.md", "reciprocal.md"),
            ("incoming.md", "center.md"),
            ("outgoing.md", "incoming.md"),
            ("reciprocal.md", "center.md"),
            ("reciprocal.md", "reciprocal.md"),
        ]
    );
}

#[test]
fn local_graph_requires_an_exact_retained_path_and_keeps_an_isolated_center() {
    let fixture = Fixture::new();
    fs::create_dir(fixture.0.join("notes")).unwrap();
    fs::write(
        fixture.0.join("notes/Isolated.md"),
        "---\ntags: [paper]\n---\n# Isolated",
    )
    .unwrap();
    let index = fixture.index();

    let graph = Graph::local(&index, "notes/Isolated.md", Filter::default()).unwrap();
    assert_eq!(graph.nodes.len(), 1);
    assert_eq!(graph.nodes[0].path, "notes/Isolated.md");
    assert!(graph.edges.is_empty());

    for path in [
        "missing.md",
        "Isolated.md",
        "notes/isolated.md",
        "./notes/Isolated.md",
        "notes\\Isolated.md",
    ] {
        assert!(
            Graph::local(&index, path, Filter::default()).is_none(),
            "{path}"
        );
    }
    assert!(Graph::local(
        &index,
        "notes/Isolated.md",
        Filter {
            exclude: &["paper"],
            ..Filter::default()
        },
    )
    .is_none());
}
