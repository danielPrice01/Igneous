use igneous_core::{
    graph::Graph,
    index::Index,
    related::{rank, Related},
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
            "igneous related {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn index(&self, notes: &[(&str, &str)]) -> Index {
        for (path, body) in notes {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, body).unwrap();
        }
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
fn ranks_by_distinct_evidence_then_exact_bytewise_path() {
    let index = Fixture::new().index(&[
        (
            "notes/source.md",
            "---\ntags: [zeta, paper, zeta, systems/core]\n---\n# Source\n\n\
             [reciprocal](../reciprocal.md) [one](../reciprocal.md#one) \
             [two](../reciprocal.md#two) [one again](../reciprocal.md#one) \
             [out](../Z%20outgoing.md) [[Z outgoing]] [self](#source) \
             [missing](../missing.md) [bad heading](../unresolved.md#missing) [[same]]",
        ),
        (
            "reciprocal.md",
            "---\ntags: [zeta, paper, paper, Systems/core]\n---\n# One\n\n# Two\n\n\
             [back](notes/source.md) [heading](notes/source.md#source)",
        ),
        ("Z outgoing.md", ""),
        ("a incoming.md", "[source](notes/source.md#source)"),
        (
            "風 tags.md",
            "---\ntags: [systems/core, paper, systems]\n---",
        ),
        ("unresolved.md", "[bad heading](notes/source.md#missing)"),
        (
            "unrelated.md",
            "---\ntags: [Paper, systems, systems/core/extra]\n---",
        ),
        ("invalid-tags.md", "---\ntags: [paper, 1]\n---"),
        ("left/same.md", ""),
        ("right/same.md", ""),
    ]);

    assert_eq!(
        rank(&index, "notes/source.md").unwrap(),
        [
            Related {
                path: "reciprocal.md",
                score: 6,
                shared_tags: vec!["paper", "zeta"],
                outgoing: true,
                incoming: true,
            },
            Related {
                path: "Z outgoing.md",
                score: 2,
                shared_tags: vec![],
                outgoing: true,
                incoming: false,
            },
            Related {
                path: "a incoming.md",
                score: 2,
                shared_tags: vec![],
                outgoing: false,
                incoming: true,
            },
            Related {
                path: "風 tags.md",
                score: 2,
                shared_tags: vec!["paper", "systems/core"],
                outgoing: false,
                incoming: false,
            },
        ]
    );
    assert!(Graph::from_index(&index)
        .edges
        .iter()
        .all(|edge| edge.from != "風 tags.md" && edge.to != "風 tags.md"));
}

#[test]
fn distinguishes_missing_exact_path_from_no_evidence() {
    assert!(rank(&Index::default(), "missing.md").is_none());
    let index = Fixture::new().index(&[(
        "notes/Isolated.md",
        "---\ntags: [paper, paper]\n---\n# Isolated\n\n[self](#isolated)",
    )]);
    assert_eq!(rank(&index, "notes/Isolated.md"), Some(vec![]));
    for path in [
        "missing.md",
        "Isolated.md",
        "notes/isolated.md",
        "./notes/Isolated.md",
        "notes\\Isolated.md",
    ] {
        assert_eq!(rank(&index, path), None, "{path}");
    }
}
