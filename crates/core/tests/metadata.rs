use igneous_core::metadata::{parse, Value};

#[test]
fn reads_frontmatter_without_touching_unknown_values_or_source() {
    let source = b"\xef\xbb\xbf---\r\nreview: {queue: local, active: True}\r\ntags: [notes, 'yes']\r\ncount: 0x10\r\nratio: .25\r\ntext: '42'\r\nempty:\r\n---\r\n# Note";
    let original = *source;
    let meta = parse(source).unwrap();
    assert_eq!(meta["count"], Value::Integer(16));
    assert_eq!(meta["ratio"], Value::Float(0.25));
    assert_eq!(meta["text"], Value::String("42".into()));
    assert_eq!(meta["empty"], Value::Null);
    assert_eq!(
        meta["tags"],
        Value::Sequence(vec![
            Value::String("notes".into()),
            Value::String("yes".into())
        ])
    );
    let Value::Mapping(review) = &meta["review"] else {
        panic!("nested mapping was not retained");
    };
    assert_eq!(review["active"], Value::Bool(true));
    assert_eq!(review["queue"], Value::String("local".into()));
    assert_eq!(*source, original);
    assert!(parse(b"# Plain Markdown").unwrap().is_empty());
    assert!(parse(b"---\n# No fields\n---").unwrap().is_empty());
}

#[test]
fn reports_second_key_with_original_byte_column() {
    let error = parse("---\r\nkey: {風: 1, 風: 2}\r\n---".as_bytes()).unwrap_err();
    assert_eq!(error.code, "duplicate_key");
    assert_eq!((error.line, error.column), (2, 15));
}

#[test]
fn handles_bare_carriage_returns_and_valid_escaped_controls() {
    let error = parse("---\na: 1\rkey: {風: 1, 風: 2}\n---".as_bytes()).unwrap_err();
    assert_eq!(error.code, "duplicate_key");
    assert_eq!((error.line, error.column), (3, 15));

    let metadata = parse(b"---\nkey: \"before\\0after\"\nplus: +.nan\nminus: -.NaN\n---").unwrap();
    assert_eq!(metadata["key"], Value::String("before\0after".into()));
    assert_eq!(metadata["plus"], Value::String("+.nan".into()));
    assert_eq!(metadata["minus"], Value::String("-.NaN".into()));
}

#[test]
fn rejects_forbidden_raw_yaml_characters_before_the_parser_can_stop_early() {
    for control in ['\0', '\u{8}', '\u{7f}', '\u{9f}', '\u{fffe}'] {
        let note = format!("---\r\nfirst: 1\rkey: 風{control}after\r\nkey: again\r\n---");
        let error = parse(note.as_bytes()).unwrap_err();
        assert_eq!(
            (error.code, error.line, error.column),
            ("invalid_yaml", 3, 9)
        );
    }
}

#[test]
fn rejects_nonportable_constructs() {
    for (yaml, code) in [
        ("[one, two]", "invalid_metadata"),
        ("true: value", "invalid_key"),
        ("? [one, two]\n: value", "invalid_key"),
        ("key: &alias item\nref: *alias", "unsupported_yaml"),
        ("key: !custom item", "unsupported_yaml"),
        ("key: .inf", "invalid_number"),
        ("key: 9223372036854775808", "invalid_number"),
        ("key: [value", "invalid_yaml"),
        ("key: value\n...\n--- {another: doc}", "invalid_yaml"),
    ] {
        let input = format!("---\n{yaml}\n---\n");
        assert_eq!(parse(input.as_bytes()).unwrap_err().code, code, "{yaml}");
    }
}

#[test]
fn bounds_yaml_depth_and_reports_invalid_frontmatter() {
    let source = format!("---\nkey: {}x{}\n---", "[".repeat(40), "]".repeat(40));
    assert_eq!(parse(source.as_bytes()).unwrap_err().code, "yaml_limit");
    assert_eq!(
        parse(b"---\nno closing fence").unwrap_err().code,
        "unterminated_frontmatter"
    );
    let utf8 = parse(b"# Heading\n\xff").unwrap_err();
    assert_eq!((utf8.code, utf8.line, utf8.column), ("invalid_utf8", 2, 1));
    let utf8 = parse(b"---\r\nfirst: 1\rsecond: \xff\r\n---").unwrap_err();
    assert_eq!((utf8.code, utf8.line, utf8.column), ("invalid_utf8", 3, 9));

    let mut many_events = String::from("---\nkey: [");
    many_events.push_str(&"0,".repeat(17_000));
    many_events.push_str("0]\n---");
    assert_eq!(
        parse(many_events.as_bytes()).unwrap_err().code,
        "yaml_limit"
    );
}
