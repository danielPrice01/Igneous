use igneous_core::{index::Index, labels::Filter, metadata::Value, workspace::Workspace};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "igneous index {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn builds_a_read_only_snapshot_and_filters_in_portable_path_order() {
    let root = Fixture::new();
    let notes = [
        (
            "Zebra.MD",
            "---\ntitle: Tagged\ntags: [systems, Systems, systems]\n---",
        ),
        ("a note.md", "---\ntags: systems\ntitle: false\n---"),
        ("gone.md", "# Excluded"),
        ("風.md", "---\na: 1\na: 2\n---"),
    ];
    for (name, source) in notes {
        fs::write(root.0.join(name), source).unwrap();
    }
    let workspace = Workspace::resolve(&root.0, None, None).unwrap();
    let index = Index::build(&workspace, &["gone.md".into()]).unwrap();
    let documents: Vec<_> = index.documents(Filter::default()).collect();
    assert_eq!(
        documents
            .iter()
            .map(|doc| doc.path.as_str())
            .collect::<Vec<_>>(),
        ["Zebra.MD", "a note.md", "風.md"]
    );
    assert_eq!(documents[0].title, "Tagged");
    assert_eq!(documents[0].tags, ["Systems", "systems"]);
    assert_eq!(documents[1].title, "a note");
    assert_eq!(
        documents[1].metadata.as_ref().unwrap()["tags"],
        Value::String("systems".into())
    );
    assert!(documents[1].tags.is_empty());
    assert!(documents[2].metadata.is_none());
    let matching: Vec<_> = index
        .documents(Filter {
            any: &["Systems"],
            ..Filter::default()
        })
        .map(|doc| doc.path.as_str())
        .collect();
    assert_eq!(matching, ["Zebra.MD"]);
    assert_eq!(
        index
            .diagnostics()
            .iter()
            .map(|diag| (diag.code, diag.warning))
            .collect::<Vec<_>>(),
        [
            ("duplicate_tag", true),
            ("invalid_tags", false),
            ("invalid_title", false),
            ("duplicate_key", false)
        ]
    );
    assert_eq!(index.diagnostics()[3].position, Some((3, 1)));
    for (name, source) in notes {
        assert_eq!(fs::read(root.0.join(name)).unwrap(), source.as_bytes());
    }
}

#[cfg(target_os = "linux")]
#[test]
fn reports_non_unicode_paths_on_their_nearest_representable_parent() {
    use std::os::unix::ffi::OsStrExt;

    let root = Fixture::new();
    let parent = root.0.join("notes");
    fs::create_dir(&parent).unwrap();
    fs::write(
        parent.join(std::ffi::OsStr::from_bytes(b"bad\xff.md")),
        "note",
    )
    .unwrap();
    fs::write(parent.join("valid.md"), "note").unwrap();
    let workspace = Workspace::resolve(&root.0, None, None).unwrap();
    let index = Index::build(&workspace, &[]).unwrap();
    assert_eq!(
        index.documents(Filter::default()).next().unwrap().path,
        "notes/valid.md"
    );
    assert_eq!(index.diagnostics().len(), 1);
    assert_eq!(index.diagnostics()[0].path, "notes");
    assert_eq!(index.diagnostics()[0].code, "unrepresentable_path");
}

#[cfg(target_os = "linux")]
#[test]
fn fresh_snapshots_keep_case_distinct_paths_and_ignore_prior_snapshots() {
    let root = Fixture::new();
    fs::write(root.0.join("Note.md"), "# Upper").unwrap();
    fs::write(root.0.join("note.md"), "# Lower").unwrap();
    let workspace = Workspace::resolve(&root.0, None, None).unwrap();
    let first = Index::build(&workspace, &[]).unwrap();
    let paths: Vec<_> = first
        .documents(Filter::default())
        .map(|note| note.path.as_str())
        .collect();
    assert_eq!(paths, ["Note.md", "note.md"]);
    fs::remove_file(root.0.join("Note.md")).unwrap();
    let fresh = Index::build(&workspace, &[]).unwrap();
    assert_eq!(
        fresh.documents(Filter::default()).next().unwrap().path,
        "note.md"
    );
    assert_eq!(fresh.documents(Filter::default()).count(), 1);
    assert_eq!(first.documents(Filter::default()).count(), 2);
}

#[test]
fn bounds_note_reads_and_continues_indexing() {
    let root = Fixture::new();
    fs::File::create(root.0.join("large.md"))
        .unwrap()
        .set_len(9 * 1024 * 1024)
        .unwrap();
    fs::write(root.0.join("small.md"), "# Small").unwrap();
    let workspace = Workspace::resolve(&root.0, None, None).unwrap();
    let index = Index::build(&workspace, &[]).unwrap();
    let documents: Vec<_> = index.documents(Filter::default()).collect();
    assert_eq!(documents.len(), 2);
    assert!(documents[0].metadata.is_none());
    assert!(documents[1].metadata.as_ref().unwrap().is_empty());
    assert_eq!(index.diagnostics()[0].code, "document_limit");
}
