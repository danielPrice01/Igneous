use igneous_core::{index::Index, labels::Filter, search, workspace::Workspace};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);
const DOCUMENT_LIMIT: usize = 8 * 1024 * 1024;
const ROW_LIMIT: usize = 100_000;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "igneous grep {}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => {
                    let fixture = Self(path);
                    fs::create_dir(fixture.0.join("notes")).unwrap();
                    return fixture;
                }
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create grep fixture: {error}"),
            }
        }
    }

    fn write(&self, path: &str, bytes: impl AsRef<[u8]>) {
        let path = self.0.join("notes").join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    fn snapshot(&self, exclusions: &[PathBuf]) -> (Workspace, Index) {
        let root = self.0.join("notes");
        let workspace = Workspace::resolve(&root, Some(&root), None).unwrap();
        let index = Index::build(&workspace, exclusions).unwrap();
        (workspace, index)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn matches_literal_text_in_raw_lines_in_path_and_line_order() {
    let fixture = Fixture::new();
    fixture.write("z/風.md", "  É. \r\n");
    fixture.write(
        "a note.md",
        "---\r\ntitle: É.\r\n---\r\nÉ. É.\nÉ! é. é!\n\n\tÉ.\r",
    );
    fixture.write("empty.md", "");
    let (workspace, index) = fixture.snapshot(&[]);
    let grep = |query| search::grep(&workspace, &index, query, Filter::default());
    let matches = grep("É.").unwrap();
    let rows: Vec<_> = matches
        .iter()
        .map(|row| (row.path, row.line, row.text.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("a note.md", 2, "title: É."),
            ("a note.md", 4, "É. É."),
            ("a note.md", 7, "\tÉ.\r"),
            ("z/風.md", 1, "  É. "),
        ]
    );
    let spaces = grep("  ").unwrap();
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].text, "  É. ");
    assert!(grep("title: É.\n---").unwrap().is_empty());
    assert_eq!(grep("").unwrap_err().kind(), ErrorKind::InvalidInput);
}

#[test]
fn uses_snapshot_membership_and_labels_but_reads_current_contents() {
    let fixture = Fixture::new();
    for (path, tags) in [
        ("selected.md", "paper, systems, attention"),
        ("archived.md", "paper, systems, attention, archived"),
        ("no_any.md", "paper, systems, other"),
        ("no_all.md", "paper, attention"),
        ("excluded.md", "paper, systems, attention"),
    ] {
        fixture.write(path, format!("---\ntags: [{tags}]\n---\nstale\n"));
    }
    let (workspace, index) = fixture.snapshot(&["excluded.md".into()]);
    for path in ["archived.md", "no_any.md", "no_all.md"] {
        // A filtered-out document must not be opened or decoded.
        fixture.write(path, [0xff]);
    }
    // Simulate an external replacement, including changed labels.
    fixture.write("replacement", "---\ntags: [changed]\n---\ncurrent\n");
    fs::remove_file(workspace.root().join("selected.md")).unwrap();
    fs::rename(
        workspace.root().join("replacement"),
        workspace.root().join("selected.md"),
    )
    .unwrap();
    fixture.write("new.md", "current\n");
    fixture.write("excluded.md", "current\n");
    let grep = |query| {
        search::grep(
            &workspace,
            &index,
            query,
            Filter {
                all: &["paper", "systems"],
                any: &["attention", "vision"],
                exclude: &["archived"],
            },
        )
    };
    assert!(grep("stale").unwrap().is_empty());
    let matches = grep("current").unwrap();
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].path, "selected.md");
    assert_eq!(matches[0].line, 4);
    assert_eq!(matches[0].text, "current");
}

#[test]
fn fails_on_a_missing_or_invalid_selected_note() {
    let fixture = Fixture::new();
    fixture.write("a.md", "hit\n");
    fixture.write("z.md", "hit\n");
    let (workspace, index) = fixture.snapshot(&[]);
    let grep = || search::grep(&workspace, &index, "hit", Filter::default());

    fs::remove_file(workspace.root().join("z.md")).unwrap();
    let error = grep().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::NotFound);
    assert!(error.to_string().contains("z.md"));

    fixture.write("z.md", b"hit\n\xff");
    let error = grep().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("z.md"));
}

#[cfg(unix)]
#[test]
fn skips_undiscovered_symlinks_and_refuses_file_and_directory_swaps() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let outside = fixture.0.join("outside");
    fs::create_dir(&outside).unwrap();
    fs::write(outside.join("note.md"), "hit\n").unwrap();
    fixture.write("file.md", "hit\n");
    fixture.write("dir/note.md", "hit\n");
    let root = fixture.0.join("notes");
    symlink(outside.join("note.md"), root.join("skipped.md")).unwrap();
    symlink(&outside, root.join("skipped")).unwrap();
    let (workspace, index) = fixture.snapshot(&[]);
    let grep = || search::grep(&workspace, &index, "hit", Filter::default());
    assert_eq!(grep().unwrap().len(), 2);

    fs::remove_file(root.join("file.md")).unwrap();
    symlink(outside.join("note.md"), root.join("file.md")).unwrap();
    assert!(grep().unwrap_err().to_string().contains("file.md"));
    fs::remove_file(root.join("file.md")).unwrap();
    fixture.write("file.md", "hit\n");

    fs::rename(root.join("dir"), fixture.0.join("moved")).unwrap();
    symlink(&outside, root.join("dir")).unwrap();
    assert!(grep().unwrap_err().to_string().contains("dir/note.md"));
}

#[test]
fn fails_when_current_note_exceeds_the_document_limit() {
    let fixture = Fixture::new();
    fixture.write("a.md", "");
    let (workspace, index) = fixture.snapshot(&[]);
    let grep = || search::grep(&workspace, &index, "not present", Filter::default());
    let mut bytes = vec![b'x'; DOCUMENT_LIMIT];
    fixture.write("a.md", &bytes);
    assert!(grep().unwrap().is_empty());
    bytes.push(b'x');
    fixture.write("a.md", bytes);
    let error = grep().unwrap_err();
    assert_eq!(error.kind(), ErrorKind::InvalidData);
    assert!(error.to_string().contains("a.md"));
}

#[test]
fn bounds_total_result_text_and_recounts_the_path_for_each_row() {
    let fixture = Fixture::new();
    fixture.write("a.md", "");
    fixture.write("b.md", "");
    let (workspace, index) = fixture.snapshot(&[]);
    let grep = || search::grep(&workspace, &index, "x", Filter::default());

    // Three rows, including two in the same note, with total path and text
    // exactly 16 MiB. Each note still fits the individual document budget.
    let mut first = vec![b'x'; DOCUMENT_LIMIT - 7];
    first.extend(b"\nx");
    let mut second = vec![b'x'; DOCUMENT_LIMIT - 6];
    fixture.write("a.md", first);
    fixture.write("b.md", &second);
    assert_eq!(grep().unwrap().len(), 3);
    second.push(b'x');
    fixture.write("b.md", second);
    assert_eq!(grep().unwrap_err().kind(), ErrorKind::InvalidData);
}

#[test]
fn bounds_total_match_rows_across_documents() {
    let fixture = Fixture::new();
    fixture.write("a.md", "");
    fixture.write("b.md", "");
    let (workspace, index) = fixture.snapshot(&[]);
    let grep = || search::grep(&workspace, &index, "x", Filter::default());
    let half = "x\n".repeat(ROW_LIMIT / 2);
    fixture.write("a.md", &half);
    fixture.write("b.md", &half);
    assert_eq!(grep().unwrap().len(), ROW_LIMIT);
    fixture.write("b.md", half + "x\n");
    assert_eq!(grep().unwrap_err().kind(), ErrorKind::InvalidData);
}
