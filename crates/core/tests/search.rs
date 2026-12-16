use igneous_core::{index::Index, labels::Filter, search, workspace::Workspace};
use std::{fs, path::PathBuf};

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn fuzzy_search_orders_by_quality_field_then_path() {
    let fixture =
        Fixture(std::env::temp_dir().join(format!("igneous fuzzy {}", std::process::id())));
    fs::create_dir(&fixture.0).unwrap();
    for (path, title, tags) in [
        ("a.md", "Énergie Lab", "paper, archived"),
        ("b.md", "ÉNERGIE LAB", "paper"),
        ("c.md", "Énergie Laboratory", "paper"),
        ("d.md", "A New Énergie Lab", "paper"),
        ("e.md", "ÉNergie Today Laboratory", "paper"),
        ("energie lab.md", "Other", "systems"),
        ("smoke.md", "Other", "systems"),
        ("z.md", "Smoke Check", "paper"),
    ] {
        fs::write(
            fixture.0.join(path),
            format!("---\ntitle: {title}\ntags: [{tags}]\n---\n"),
        )
        .unwrap();
    }
    let workspace = Workspace::resolve(&fixture.0, Some(&fixture.0), None).unwrap();
    let index = Index::build(&workspace, &[]).unwrap();
    let paths = |query, filter| {
        search::fuzzy(&index, query, filter)
            .unwrap()
            .into_iter()
            .map(|node| node.path.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        paths(" ÉNERGIE LAB ", Filter::default()),
        ["a.md", "b.md", "c.md", "d.md", "e.md"]
    );
    assert_eq!(
        paths(
            "énergie lab",
            Filter {
                all: &["paper"],
                exclude: &["archived"],
                ..Filter::default()
            },
        ),
        ["b.md", "c.md", "d.md", "e.md"]
    );
    assert_eq!(paths("B.MD", Filter::default()), ["b.md", "energie lab.md"]);
    assert_eq!(paths("smoke", Filter::default()), ["z.md", "smoke.md"]);
    let unaccented = paths("energie lab", Filter::default());
    assert_eq!(unaccented.first(), Some(&"energie lab.md"));
    assert!(!unaccented.contains(&"b.md"));
    assert!(paths("énergie  lab", Filter::default())
        .iter()
        .all(|path| *path != "b.md"));
    assert!(paths("zzzz", Filter::default()).is_empty());
    assert!(search::fuzzy(&index, "\u{2003}", Filter::default()).is_none());
}
