use igneous_core::{
    index::{Document, Index},
    labels::Filter,
    metadata,
    query::DocumentFilter,
    search,
    workspace::Workspace,
};
use std::{fs, path::PathBuf};

fn document(fields: &str, tags: &[&str]) -> Document {
    let source = format!("---\n{fields}\n---\n");
    Document {
        path: "paper.md".into(),
        title: "Paper".into(),
        tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
        metadata: Some(metadata::parse(source.as_bytes()).unwrap()),
    }
}

#[test]
fn combines_label_year_status_and_exact_authors() {
    let note = document(
        "year: 2025\nstatus: Reading\nauthors: [Zoë Pérez, 李雷, Zoë Pérez]\nextra: {id: 42}",
        &["paper", "systems"],
    );
    let mut filter = DocumentFilter {
        labels: Filter {
            all: &["paper"],
            any: &["nlp", "systems"],
            exclude: &["archived"],
        },
        year: Some(2025),
        status: Some("Reading"),
        authors: &["李雷", "Zoë Pérez"],
    };
    assert!(filter.matches(&note));

    for authors in [
        &["李雷", "Missing"][..],
        &["zoë Pérez"],
        &["Zoe\u{308} Pérez"],
        &["Zoë"],
        &["Zoë Pérez "],
    ] {
        filter.authors = authors;
        assert!(!filter.matches(&note), "{authors:?}");
    }
    filter.authors = &["Zoë Pérez"];
    filter.status = Some("reading");
    assert!(!filter.matches(&note));
    filter.status = Some("Reading");
    filter.year = Some(2024);
    assert!(!filter.matches(&note));
    filter.year = Some(2025);
    filter.labels.exclude = &["systems"];
    assert!(!filter.matches(&note));
    filter.labels.exclude = &[];
    filter.labels.any = &["nlp"];
    assert!(!filter.matches(&note));
    filter.labels.any = &["systems"];
    filter.labels.all = &["Paper"];
    assert!(!filter.matches(&note));
}

#[test]
fn requires_valid_types_only_for_queried_fields() {
    for fields in ["other: 2025", "year: '2025'", "year: 2025.0", "year: null"] {
        let note = document(fields, &["paper"]);
        assert!(DocumentFilter::default().matches(&note), "{fields}");
        assert!(!DocumentFilter {
            year: Some(2025),
            ..DocumentFilter::default()
        }
        .matches(&note));
    }
    let boundary_year = document("year: -9223372036854775808", &[]);
    assert!(DocumentFilter {
        year: Some(i64::MIN),
        ..DocumentFilter::default()
    }
    .matches(&boundary_year));
    for fields in ["other: 'true'", "status: true", "status: [true]"] {
        let note = document(fields, &[]);
        assert!(!DocumentFilter {
            status: Some("true"),
            ..DocumentFilter::default()
        }
        .matches(&note));
    }
    for fields in [
        "author: Zoë Pérez",
        "authors: Zoë Pérez",
        "authors: []",
        "authors: [Zoë Pérez, 42]",
        "authors: [Zoë Pérez, '']",
        "authors: [Zoë Pérez, ' leading']",
        "authors: [Zoë Pérez, \"trailing\\u00A0\"]",
    ] {
        let note = document(fields, &["paper"]);
        assert!(DocumentFilter::from(Filter {
            all: &["paper"],
            ..Filter::default()
        })
        .matches(&note));
        assert!(
            !DocumentFilter {
                authors: &["Zoë Pérez"],
                ..DocumentFilter::default()
            }
            .matches(&note),
            "{fields}"
        );
    }
}

struct Fixture(PathBuf);

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn filters_both_search_modes_without_changing_order() {
    let fixture = Fixture(
        std::env::temp_dir().join(format!("igneous metadata query {}", std::process::id())),
    );
    fs::create_dir(&fixture.0).unwrap();
    for (path, title, year, status, authors, tags) in [
        ("z.md", "Energy", "2025", "read", "[李雷]", "[paper]"),
        ("b.md", "Energy", "2025", "read", "[李雷]", "[paper]"),
        ("a.md", "Energy lab", "2025", "read", "[李雷]", "[paper]"),
        ("m.md", "Energy", "2024", "read", "[李雷]", "[paper]"),
        ("n.md", "Energy", "2025", "new", "[李雷]", "[paper]"),
        ("o.md", "Energy", "2025", "read", "[Zoë]", "[paper]"),
        ("p.md", "Energy", "2025", "read", "[李雷]", "[archived]"),
    ] {
        fs::write(
            fixture.0.join(path),
            format!(
                "---\ntitle: {title}\nyear: {year}\nstatus: {status}\nauthors: {authors}\ntags: {tags}\n---\nhit one\nspacer\nhit two\n"
            ),
        )
        .unwrap();
    }
    fs::write(
        fixture.0.join("energy-broken.md"),
        "---\nyear: [\n---\nhit\n",
    )
    .unwrap();
    let workspace = Workspace::resolve(&fixture.0, Some(&fixture.0), None).unwrap();
    let index = Index::build(&workspace, &[]).unwrap();
    let broken = index
        .documents(Filter::default())
        .find(|doc| doc.path == "energy-broken.md")
        .unwrap();
    assert!(broken.metadata.is_none());
    assert!(DocumentFilter::default().matches(broken));
    for filter in [
        DocumentFilter {
            year: Some(2025),
            ..DocumentFilter::default()
        },
        DocumentFilter {
            status: Some("read"),
            ..DocumentFilter::default()
        },
        DocumentFilter {
            authors: &["李雷"],
            ..DocumentFilter::default()
        },
    ] {
        assert!(!filter.matches(broken));
    }

    let label_filter = || Filter {
        all: &["paper"],
        ..Filter::default()
    };
    let filter = || DocumentFilter {
        labels: label_filter(),
        year: Some(2025),
        status: Some("read"),
        authors: &["李雷"],
    };
    let paths = |filter| {
        search::fuzzy_with_metadata(&index, "energy", filter)
            .unwrap()
            .into_iter()
            .map(|doc| doc.path.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(paths(filter()), ["b.md", "z.md", "a.md"]);

    let legacy_fuzzy = search::fuzzy(&index, "energy", label_filter());
    let legacy_grep = search::grep(&workspace, &index, "hit", label_filter()).unwrap();
    assert_eq!(
        legacy_fuzzy,
        search::fuzzy_with_metadata(&index, "energy", DocumentFilter::from(label_filter()))
    );
    assert_eq!(
        legacy_grep,
        search::grep_with_metadata(
            &workspace,
            &index,
            "hit",
            DocumentFilter::from(label_filter())
        )
        .unwrap()
    );

    fs::remove_file(fixture.0.join("m.md")).unwrap();
    let rows = search::grep_with_metadata(&workspace, &index, "hit", filter()).unwrap();
    let rows: Vec<_> = rows.iter().map(|row| (row.path, row.line)).collect();
    assert_eq!(
        rows,
        [
            ("a.md", 8),
            ("a.md", 10),
            ("b.md", 8),
            ("b.md", 10),
            ("z.md", 8),
            ("z.md", 10),
        ]
    );
}
