use igneous_core::labels::{edit, extract};
use igneous_core::metadata::parse;

fn replace(source: &str, tags: &[&str]) -> String {
    let tags: Vec<_> = tags.iter().map(ToString::to_string).collect();
    let Some(edit) = edit(source, &tags).unwrap() else {
        return source.to_string();
    };
    let mut result = source.to_string();
    result.replace_range(edit.range, &edit.replacement);
    result
}

#[test]
fn changes_only_the_tags_value_and_keeps_unknown_metadata_and_body_bytes() {
    let old = "\u{feff}---\r\nreview: {tags: [nested], '風': [yes]}\r\n\
               'tags' : [old, 'c#']  # keep\r\ntitle: \"Untouched\"\r\n---\r\n# Body";
    let updated = replace(old, &["風", "true", "\"quoted\"", "a\nb", "\u{1}b"]);
    assert_eq!(
        updated,
        old.replace(
            "[old, 'c#']",
            r#"["風", "true", "\"quoted\"", "a\nb", "\u0001b"]"#
        )
    );
    assert_eq!(
        extract(&parse(updated.as_bytes()).unwrap()).unwrap().tags,
        ["\u{1}b", "\"quoted\"", "a\nb", "true", "風"]
    );
}

#[test]
fn replaces_block_sequences_without_touching_comments_outside_the_tags() {
    for entries in ["- previous\n- second", "  - previous\n  - second"] {
        let old = format!(
            "---\ntags: # label comments\n{entries}\n# title comment\ntitle: 'Preserve'\n---\nBody\n"
        );
        let updated = replace(&old, &["systems/io"]);
        assert_eq!(
            updated,
            format!(
                "---\ntags: # label comments\n{}  [\"systems/io\"]\n# title comment\ntitle: 'Preserve'\n---\nBody\n",
                &entries[..entries.find('-').unwrap()]
            )
        );
    }
    let old = "---\ntags:\n  - first\n  - last\n---";
    let updated = replace(old, &[]);
    assert_eq!(updated, "---\ntags:\n    []\n---");
}

#[test]
fn supports_flow_mappings_and_multiline_flow_sequences() {
    assert_eq!(
        replace(
            "---\n{title: café, tags: [\n  before,\n  other\n], year: 2025}\n---",
            &["x"]
        ),
        "---\n{title: café, tags: [\"x\"], year: 2025}\n---"
    );
    assert_eq!(
        replace("---\n{title: café}\n---", &["x"]),
        "---\n{tags: [\"x\"], title: café}\n---"
    );
    assert_eq!(replace("---\n{}\n---", &["x"]), "---\n{tags: [\"x\"]}\n---");
}

#[test]
fn creates_frontmatter_only_when_needed_and_preserves_unchanged_spelling() {
    assert_eq!(
        replace("\u{feff}Body\r\n---\r\nLater", &["x"]),
        "\u{feff}---\r\ntags: [\"x\"]\r\n---\r\nBody\r\n---\r\nLater"
    );
    assert_eq!(replace("Body", &[]), "Body");
    assert_eq!(
        replace("---\n# metadata\n---", &["x"]),
        "---\n# metadata\ntags: [\"x\"]\n---"
    );
    let old = "---\ntags: [flow, 'literal']\n---";
    assert_eq!(replace(old, &["flow", "literal"]), old);
}

#[test]
fn rejects_malformed_metadata_invalid_labels_and_edits_that_might_remove_comments() {
    for old in [
        "---\ntags: null\n---",
        "---\ntags: [valid, 5]\n---",
        "---\ntags: ['']\n---",
        "---\ntags: {}\n---",
        "---\ntags: [a]\n\"tags\": [b]\n---",
        "---\nkey: &anchor saved\ntags: [before]\n---",
        "---\nkey: [missing\n---",
        "---\ntags: [before]\n",
        "---\ntags:\n  - a # important\n  - b\n---",
        "---\ntags: [\n  a, # important\n  b\n]\n---",
    ] {
        assert!(edit(old, &["changed".into()]).is_err(), "{old}");
    }
    for invalid in [vec![""], vec!["trim "], vec!["\u{a0}trim"], vec!["x", "x"]] {
        let invalid: Vec<_> = invalid.into_iter().map(ToString::to_string).collect();
        assert!(edit("Body", &invalid).is_err());
    }
    assert!(edit("Body", &["a".repeat(64 * 1024)]).is_err());
}
#[test]
fn inserts_first_tags_into_block_mapping_without_changing_existing_bytes() {
    for (source, expected) in [
        (
            "---\ntitle: Paper\n---\nBody",
            "---\ntitle: Paper\ntags: [\"new\"]\n---\nBody",
        ),
        (
            "---\r\n  'title': Paper # keep\r\n---\r\nBody",
            "---\r\n  'title': Paper # keep\r\n  tags: [\"new\"]\r\n---\r\nBody",
        ),
    ] {
        let edit = igneous_core::labels::edit(source, &["new".to_owned()])
            .unwrap()
            .unwrap();
        let mut actual = source.to_owned();
        actual.replace_range(edit.range, &edit.replacement);
        assert_eq!(actual, expected);
    }
}

#[test]
fn inserts_tags_next_to_an_explicit_yaml_key() {
    let source = "---\n?\n  title\n: Paper\n---\nBody";
    let edit = igneous_core::labels::edit(source, &["new".into()])
        .unwrap()
        .unwrap();
    let mut actual = source.to_owned();
    actual.replace_range(edit.range, &edit.replacement);
    assert_eq!(
        actual,
        "---\n?\n  title\n: Paper\ntags: [\"new\"]\n---\nBody"
    );
}

#[test]
fn inserts_tags_before_a_yaml_document_end_marker() {
    let source = "---\r\ntitle: Paper\r\n... # keep marker\r\n# keep comment\r\n---\r\nBody";
    let edit = igneous_core::labels::edit(source, &["new".into()])
        .unwrap()
        .unwrap();
    let mut actual = source.to_owned();
    actual.replace_range(edit.range, &edit.replacement);
    assert_eq!(
        actual,
        source.replace("... # keep", "tags: [\"new\"]\r\n... # keep")
    );
}
