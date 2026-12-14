use igneous_core::frontmatter::{extract, Error};

#[test]
fn recognizes_only_first_exact_opening_fence() {
    for input in ["", "# Heading\n---\n", " ---\n", "--- \n", "\n---\n"] {
        assert_eq!(extract(input.as_bytes()), Ok(None));
    }
    assert_eq!(extract(b"---\n---\n"), Ok(Some("")));
    assert_eq!(extract(b"---\n---"), Ok(Some("")));
}

#[test]
fn keeps_header_bytes_and_stops_at_the_first_exact_close() {
    let source = b"\xef\xbb\xbf---\r\nname: \"note\"\r\n--- \r\n---\r\nbody\r\n---\r\n";
    assert_eq!(extract(source), Ok(Some("name: \"note\"\r\n--- \r\n")));
    assert_eq!(
        extract(b"---\nvalue: yes\n---\nbody"),
        Ok(Some("value: yes\n"))
    );
}

#[test]
fn reports_malformed_or_oversized_documents() {
    assert_eq!(extract(b"---\nname: note\n"), Err(Error::Unterminated));
    assert_eq!(extract(b"---"), Err(Error::Unterminated));
    assert_eq!(extract(b"---\n---\n\xff"), Err(Error::InvalidUtf8(8)));
    let header = "#".repeat(65_535) + "\n";
    let exact = format!("---\n{header}---\n");
    assert_eq!(extract(exact.as_bytes()), Ok(Some(header.as_str())));
    let oversized = format!("---\n#{header}---\n");
    assert_eq!(extract(oversized.as_bytes()), Err(Error::TooLarge));
}
