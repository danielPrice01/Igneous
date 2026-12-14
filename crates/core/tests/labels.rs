use igneous_core::labels::{extract, Filter, InvalidTags};
use igneous_core::metadata::{parse, Value};

#[test]
fn tags_are_exact_sorted_and_deduplicated_without_touching_metadata() {
    let source = "---\ntags: [systems/io, 風, Systems, systems/io, 風, systems/io, 'true']\n---";
    let metadata = parse(source.as_bytes()).unwrap();
    let labels = extract(&metadata).unwrap();
    assert_eq!(labels.tags, ["Systems", "systems/io", "true", "風"]);
    assert_eq!(labels.duplicates, ["systems/io", "風"]);
    let Value::Sequence(tags) = &metadata["tags"] else {
        panic!("source tags should remain a sequence");
    };
    assert_eq!(tags.len(), 7);
}

#[test]
fn bad_tags_exclude_the_entire_field_but_leave_decoded_values_available() {
    for raw in [
        "null",
        "systems",
        "['']",
        "[' systems']",
        "[ok, true]",
        "[[ok]]",
    ] {
        let metadata = parse(format!("---\ntags: {raw}\n---").as_bytes()).unwrap();
        assert_eq!(extract(&metadata), Err(InvalidTags), "{raw}");
        assert!(metadata.contains_key("tags"));
    }
    for source in ["# No metadata", "---\ntags: []\n---"] {
        assert!(extract(&parse(source.as_bytes()).unwrap())
            .unwrap()
            .tags
            .is_empty());
    }
}

#[test]
fn filter_combines_all_any_and_exclusions_with_exact_matches() {
    let no_tags: &[&str] = &[];
    let filter = Filter {
        all: &["paper", "paper"],
        any: &["systems", "systems/io"],
        exclude: &["archived"],
    };
    assert!(filter.matches(&["systems/io", "paper"]));
    assert!(!filter.matches(&["systems/io"]));
    assert!(!filter.matches(&["Systems", "paper"]));
    assert!(!filter.matches(&["systems/io/network", "paper"]));
    assert!(!filter.matches(&["systems", "paper", "archived"]));
    assert!(!filter.matches(no_tags));
    assert!(Filter::default().matches(no_tags));
    assert!(Filter {
        exclude: &["archived"],
        ..Filter::default()
    }
    .matches(no_tags));
    assert!(!Filter {
        all: &["paper"],
        exclude: &["paper"],
        ..Filter::default()
    }
    .matches(&["paper"]));
}
