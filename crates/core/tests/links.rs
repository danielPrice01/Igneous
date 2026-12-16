use igneous_core::{
    completion::{document_links, heading_links},
    index::Index,
    links::{self, CursorLink, Problem, Target},
    workspace::Workspace,
};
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
        Index::build(&self.workspace(), &[]).unwrap()
    }

    fn workspace(&self) -> Workspace {
        Workspace::resolve(&self.0, None, None).unwrap()
    }
}

#[test]
fn selects_a_link_by_cursor_byte_and_returns_the_text_used_to_resolve_it() {
    let row = "風 [one](#local) [[deep/one note#風|two]] [three][ref]";
    let source = format!(
        "\u{feff}---\r\nlink: '[[hidden]]'\r\n---\r\n{row}\r\n\r\n# Local\r\n\r\n[ref]: deep/one%20note.md#風-1\r\n"
    );
    let target = "# 風\r\n\r\n# 風\r\n";
    let fixture = Fixture::new(&[("a.md", &source), ("deep/one note.md", target)]);
    let workspace = fixture.workspace();
    let at = |row, column| links::at_cursor(&workspace, "a.md", row, column).unwrap();
    let expected = |path: &str, line, target_text: Option<&str>| CursorLink::Resolved {
        source_text: source.clone(),
        target: Target {
            path: path.into(),
            heading_line: Some(line),
        },
        target_text: target_text.map(str::to_owned),
    };

    let one = row.find("[one]").unwrap();
    assert_eq!(at(4, one), expected("a.md", 6, None));
    assert_eq!(at(4, one - 1), CursorLink::None);
    assert_eq!(at(4, one + "[one](#local)".len()), CursorLink::None);
    assert_eq!(
        at(4, row.find("|two").unwrap()),
        expected("deep/one note.md", 1, Some(target))
    );
    assert_eq!(
        at(4, row.find("[three]").unwrap()),
        expected("deep/one note.md", 3, Some(target))
    );
    assert_eq!(at(2, 7), CursorLink::None);
    assert_eq!(at(8, 0), CursorLink::None);
    assert_eq!(at(9, 0), CursorLink::None);
}

#[test]
fn follows_multiline_link_spans_and_resolves_against_current_membership() {
    let source = "[multi\nline](deep/leaf.md) end\n[[leaf]]\n[heading](deep/leaf.md#gone)\n[external](https://example.test)\n[outside](../outside.md)\n";
    let fixture = Fixture::new(&[("a.md", source), ("deep/leaf.md", "# Leaf")]);
    let workspace = fixture.workspace();
    let at = |row, column| links::at_cursor(&workspace, "a.md", row, column).unwrap();
    let leaf = CursorLink::Resolved {
        source_text: source.into(),
        target: Target {
            path: "deep/leaf.md".into(),
            heading_line: None,
        },
        target_text: None,
    };
    assert_eq!(at(1, 1), leaf);
    assert_eq!(at(1, "[multi".len()), CursorLink::None);
    assert_eq!(at(1, usize::MAX), CursorLink::None);
    assert_eq!(at(2, 0), leaf);
    assert_eq!(at(2, "line](deep/leaf.md)".len()), CursorLink::None);
    assert_eq!(at(3, 0), leaf);
    fs::create_dir(fixture.0.join("other")).unwrap();
    fs::write(fixture.0.join("other/leaf.md"), "# Duplicate").unwrap();
    assert_eq!(at(3, 0), CursorLink::Unresolved(Problem::AmbiguousNote));
    assert_eq!(at(4, 0), CursorLink::Unresolved(Problem::MissingHeading));
    assert_eq!(at(5, 0), CursorLink::None);
    assert_eq!(at(6, 0), CursorLink::Unresolved(Problem::EscapesWorkspace));
    fs::remove_file(fixture.0.join("deep/leaf.md")).unwrap();
    assert_eq!(at(2, 0), CursorLink::Unresolved(Problem::MissingNote));
}

#[test]
fn completes_unambiguous_relative_destinations_in_fuzzy_order() {
    let fixture = Fixture::new(&[
        ("source/current.md", "# Current"),
        ("source/target # % [x].md", "---\ntitle: Needle\n---\n"),
        ("one/leaf.md", "# First"),
        ("two/leaf.md", "# Second"),
    ]);
    let index = fixture.index();
    let source = "source/current.md";
    let ranked = document_links(&index, source, "needle").unwrap();
    assert_eq!(ranked.len(), 1);
    assert_eq!(ranked[0].document.path, "source/target # % [x].md");
    assert_eq!(ranked[0].destination, "./target%20%23%20%25%20%5Bx%5D.md");
    let duplicate_names = document_links(&index, source, "leaf").unwrap();
    assert_eq!(
        duplicate_names
            .iter()
            .map(|item| item.destination.as_str())
            .collect::<Vec<_>>(),
        ["../one/leaf.md", "../two/leaf.md"]
    );
    for suggestion in ranked.into_iter().chain(duplicate_names) {
        fs::write(
            fixture.0.join(source),
            format!("[target]({0})\n[[{0}]]", suggestion.destination),
        )
        .unwrap();
        let refreshed = fixture.index();
        let links = refreshed.links().outgoing(source);
        assert_eq!(links.len(), 2);
        assert!(links
            .iter()
            .all(|link| { link.target.as_ref().unwrap().path == suggestion.document.path }));
    }
    assert!(document_links(&index, "missing.md", "").is_none());
    assert!(document_links(&index, source, "nothing")
        .unwrap()
        .is_empty());
}

#[test]
fn bounds_empty_completion_in_bytewise_path_order() {
    let paths: Vec<_> = (0..80).map(|n| format!("note-{n:02}.md")).collect();
    let notes: Vec<_> = paths.iter().map(|path| (path.as_str(), "# Note")).collect();
    let fixture = Fixture::new(&notes);
    let index = fixture.index();
    let items = document_links(&index, "note-79.md", "").unwrap();
    assert_eq!(items.len(), 64);
    assert_eq!(items[0].destination, "./note-00.md");
    assert_eq!(items[63].destination, "./note-63.md");
}

#[test]
fn completes_fresh_resolvable_anchors_and_preserves_heading_order() {
    let fixture = Fixture::new(&[
        ("source/current.md", "# Self {#Self_ID}"),
        (
            "one/leaf.md",
            "# 風\n\n# Other {#duplicate}\n\n# 風\n\n# Reused {#duplicate}\n\n# Spaces Here",
        ),
        ("two/leaf.md", "# Another"),
    ]);
    let workspace = fixture.workspace();
    let source = "source/current.md";
    let target = "../one/leaf.md";
    let anchors =
        |target, query, wiki| heading_links(&workspace, source, target, query, wiki).unwrap();
    let suggestions = anchors(target, "", false).unwrap();
    assert_eq!(suggestions.path, "one/leaf.md");
    assert_eq!(
        suggestions
            .items
            .iter()
            .map(|item| item.id.as_str())
            .collect::<Vec<_>>(),
        ["風", "風-1", "spaces-here"]
    );
    let repeated = anchors(target, "%E9%A2%A8", true).unwrap();
    assert_eq!(repeated.items[1].destination, "%E9%A2%A8-1");
    assert_eq!(
        anchors("", "self", false).unwrap().items[0].destination,
        "Self_ID"
    );
    assert!(anchors("leaf", "", true).is_none());
    assert!(anchors("missing.md", "", false).is_none());
    assert!(anchors("../../outside.md", "", false).is_none());
    assert!(anchors(target, "duplicate", false)
        .unwrap()
        .items
        .is_empty());
    assert_eq!(
        anchors(target, "spaces here", false).unwrap().items.len(),
        1
    );

    fs::write(
        fixture.0.join(source),
        format!("[heading]({target}#{})", repeated.items[1].destination),
    )
    .unwrap();
    assert_eq!(
        fixture.index().links().outgoing(source)[0]
            .target
            .as_ref()
            .unwrap()
            .heading_line,
        Some(5)
    );
    fs::write(fixture.0.join("one/leaf.md"), "# Removed").unwrap();
    assert!(anchors(target, "風", false).unwrap().items.is_empty());
}

#[test]
fn completes_headings_in_the_same_unescaped_destination_navigation_resolves() {
    let fixture = Fixture::new(&[
        ("source.md", "# Source"),
        ("A&B.md", "# Actual"),
        ("A&amp;B.md", "# Different"),
    ]);
    let workspace = fixture.workspace();
    let suggestions = heading_links(&workspace, "source.md", "A&amp;B.md", "", false)
        .unwrap()
        .unwrap();
    assert_eq!(suggestions.path, "A&B.md");
    let anchor = &suggestions.items[0].destination;
    assert_eq!(anchor, "actual");
    fs::write(
        fixture.0.join("source.md"),
        format!("[note](A&amp;B.md#{anchor})"),
    )
    .unwrap();
    let index = fixture.index();
    let target = index.links().outgoing("source.md")[0]
        .target
        .as_ref()
        .unwrap();
    assert_eq!(target.path, suggestions.path);
    assert_eq!(target.heading_line, Some(1));
    assert!(
        heading_links(&workspace, "source.md", "A&amp;B.md&num;old", "", false)
            .unwrap()
            .is_none()
    );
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
