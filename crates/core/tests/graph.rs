use igneous_core::{
    graph::{Edge, Graph},
    index::Index,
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

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn builds_an_empty_graph_from_an_empty_workspace() {
    let index = Fixture::new().index();
    let graph = Graph::from_index(&index);
    assert!(graph.nodes.is_empty());
    assert!(graph.edges.is_empty());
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
