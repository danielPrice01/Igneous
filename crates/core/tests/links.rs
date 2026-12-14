use igneous_core::{index::Index, links::Problem, workspace::Workspace};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new(notes: &[(&str, &str)]) -> Self {
        let root = std::env::temp_dir().join(format!(
            "igneous links {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        for (path, text) in notes {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        Self(root)
    }

    fn index(&self) -> Index {
        Index::build(&Workspace::resolve(&self.0, None, None).unwrap(), &[]).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn extracts_only_explicit_document_links_and_resolves_heading_lines() {
    let fixture = Fixture::new(&[
        ("a.md", "---\nlink: '[[secret]]'\n---\n[normal](deep/one%20note.md#風-1)\n[w][ref]\n[[deep/one note#風|title]]\n`[[secret]]`\n\n```\n[[secret]]\n```\n\n![image](secret.md)\n<https://example.test/a.md>\n[download](file.pdf)\n\n[ref]: deep/one%20note.md#custom\n"),
        ("deep/one note.md", "# 風\n\n# 風\n\n# Extra {#custom}\n"),
        ("secret.md", "# Secret"),
    ]);
    let index = fixture.index();
    let links = index.links().outgoing("a.md");
    let lines: Vec<_> = links
        .iter()
        .map(|link| (link.line, link.target.as_ref().unwrap().heading_line))
        .collect();
    assert_eq!(lines, [(4, Some(3)), (5, Some(5)), (6, Some(1))]);
    assert!(links
        .iter()
        .all(|link| link.target.as_ref().unwrap().path == "deep/one note.md"));
    assert_eq!(index.links().backlinks("deep/one note.md"), ["a.md"]);
    assert!(index.links().backlinks("secret.md").is_empty());
}

#[test]
fn classifies_ambiguity_missing_links_and_workspace_escapes() {
    let fixture = Fixture::new(&[
        ("a.md", "[[leaf]]\n[[absent]]\n[x](../outside.md)\n[x](%2e%2e/outside.md)\n[x](deep%2Fleaf.md)\n[x](deep/leaf.md#missing)\n[[deep/leaf#Repeat]]\n"),
        ("deep/leaf.md", "# Repeat\n\n# Repeat"),
        ("other/leaf.md", "# Other"),
    ]);
    let index = fixture.index();
    let problems: Vec<_> = index
        .links()
        .outgoing("a.md")
        .iter()
        .map(|link| *link.target.as_ref().unwrap_err())
        .collect();
    assert_eq!(
        problems,
        [
            Problem::AmbiguousNote,
            Problem::MissingNote,
            Problem::EscapesWorkspace,
            Problem::EscapesWorkspace,
            Problem::InvalidDestination,
            Problem::MissingHeading,
            Problem::AmbiguousHeading,
        ]
    );
    assert!(index.links().backlinks("deep/leaf.md").is_empty());
}

#[test]
fn backlinks_include_cycles_and_self_links_and_disappear_on_rebuild() {
    let fixture = Fixture::new(&[
        ("a.md", "# Self\n\n[self](#self) [b](b.md) [again](b.md)"),
        ("b.md", "[a](a.md)"),
        ("sub/b.md", "# Other"),
    ]);
    let original = fixture.index();
    assert_eq!(original.links().backlinks("a.md"), ["a.md", "b.md"]);
    assert_eq!(original.links().backlinks("b.md"), ["a.md"]);
    fs::remove_file(fixture.0.join("b.md")).unwrap();
    let refreshed = fixture.index();
    assert_eq!(refreshed.links().backlinks("a.md"), ["a.md"]);
    assert!(refreshed.links().backlinks("b.md").is_empty());
}

#[test]
fn preserves_marks_and_distinguishes_links_from_directory_paths_and_transclusion() {
    let fixture = Fixture::new(&[
        ("sub/a.md", "[[.]] [[%2e]] [directory](note%2emd/) ![[secret]] \\![[note#Café]] [slug](note.md#cafe%CC%81)"),
        ("sub/note.md", "# Cafe\u{301}"),
        ("sub/secret.md", "# Transcluded"),
        ("sub.md", "# Not a directory target"),
    ]);
    let index = fixture.index();
    let links = index.links().outgoing("sub/a.md");
    assert_eq!(links.len(), 2);
    assert!(links
        .iter()
        .all(|link| link.target.as_ref().is_ok_and(|target| {
            target.path == "sub/note.md" && target.heading_line == Some(1)
        })));
    assert_eq!(index.links().backlinks("sub/note.md"), ["sub/a.md"]);
    assert!(index.links().backlinks("sub.md").is_empty());
    assert!(index.links().backlinks("sub/secret.md").is_empty());
}

#[cfg(unix)]
#[test]
fn percent_encoded_colon_is_not_a_uri_scheme() {
    let fixture = Fixture::new(&[
        (
            "a.md",
            "[local](./with%3Acolon.md) [remote](https://example.test/with%3Acolon.md)",
        ),
        ("with:colon.md", "# Valid Unix filename"),
    ]);
    let index = fixture.index();
    assert_eq!(index.links().outgoing("a.md").len(), 1);
    assert_eq!(index.links().backlinks("with:colon.md"), ["a.md"]);
}
