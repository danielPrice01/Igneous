//! Read, edit and filter a note's canonical `tags` list.

use crate::metadata::{self, Metadata, Value};
use std::collections::BTreeSet;
use std::fmt::Write;
use std::ops::Range;

/// Distinct labels and the labels that occurred more than once, both sorted.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Labels<'a> {
    pub tags: Vec<&'a str>,
    pub duplicates: Vec<&'a str>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidTags;

/// Read the canonical field without altering the decoded metadata.
pub fn extract(metadata: &Metadata) -> Result<Labels<'_>, InvalidTags> {
    let Some(value) = metadata.get("tags") else {
        return Ok(Labels::default());
    };
    let Value::Sequence(values) = value else {
        return Err(InvalidTags);
    };
    let mut tags = BTreeSet::new();
    let mut duplicates = BTreeSet::new();
    for value in values {
        let Value::String(tag) = value else {
            return Err(InvalidTags);
        };
        if !valid_tag(tag) {
            return Err(InvalidTags);
        }
        if !tags.insert(tag.as_str()) {
            duplicates.insert(tag.as_str());
        }
    }
    Ok(Labels {
        tags: tags.into_iter().collect(),
        duplicates: duplicates.into_iter().collect(),
    })
}

fn valid_tag(tag: &str) -> bool {
    !tag.is_empty() && tag.trim() == tag
}

/// The single byte splice needed to edit the tags. It does not write a file.
#[derive(Debug, PartialEq, Eq)]
pub struct Edit {
    pub range: Range<usize>,
    pub replacement: String,
}

/// Plan a lossless replacement of the canonical list with distinct valid tags.
///
/// Refuses invalid frontmatter and replacements that could discard a comment.
/// With no frontmatter, a nonempty list creates a header before the body.
pub fn edit(source: &str, tags: &[String]) -> Result<Option<Edit>, String> {
    let mut unique = BTreeSet::new();
    for tag in tags {
        if !valid_tag(tag) || !unique.insert(tag.as_str()) {
            return Err(
                "tags must be distinct nonempty strings without surrounding whitespace".into(),
            );
        }
    }
    let header = metadata::extract_header(source.as_bytes()).map_err(describe)?;
    let (mut expected, layout) = if let Some(header) = header {
        metadata::parse_header(header).map_err(describe)?
    } else {
        (Metadata::new(), metadata::Layout::default())
    };
    extract(&expected).map_err(|_| "existing tags must be a list of valid strings")?;
    let list = Value::Sequence(tags.iter().cloned().map(Value::String).collect());
    if expected.get("tags") == Some(&list) || (tags.is_empty() && !expected.contains_key("tags")) {
        return Ok(None);
    }
    expected.insert("tags".into(), list);

    let flow = flow_list(tags);
    let newline = match source.split_once('\n') {
        Some((first, _)) if first.ends_with('\r') => "\r\n",
        _ => "\n",
    };
    let edit = if let Some(header) = header {
        let offset = source.find('\n').expect("header has an opening line") + 1;
        let (range, replacement) = match layout.tags {
            Some(range) => replace_list(header, range, flow)?,
            None => insert_list(header, layout.root, expected.len() > 1, &flow, newline)?,
        };
        Edit {
            range: offset + range.start..offset + range.end,
            replacement,
        }
    } else {
        let start = source.len() - source.strip_prefix('\u{feff}').unwrap_or(source).len();
        Edit {
            range: start..start,
            replacement: format!("---{newline}tags: {flow}{newline}---{newline}"),
        }
    };

    let mut candidate = source.to_owned();
    candidate.replace_range(edit.range.clone(), &edit.replacement);
    if metadata::parse(candidate.as_bytes()).map_err(describe)? != expected {
        return Err("could not replace tags without changing other metadata".into());
    }
    Ok(Some(edit))
}

fn describe(error: metadata::Diagnostic) -> String {
    format!(
        "line {}, column {}: {}",
        error.line, error.column, error.message
    )
}

fn insert_list(
    header: &str,
    root: Option<usize>,
    has_other_fields: bool,
    flow: &str,
    newline: &str,
) -> Result<(Range<usize>, String), String> {
    let mut indent = "";
    if let Some(root) = root {
        if header[root..].starts_with('{') {
            let point = root + 1;
            let separator = if has_other_fields { ", " } else { "" };
            return Ok((point..point, format!("tags: {flow}{separator}")));
        }
        indent = &header[line_start(header, root)..root];
        if !indent.bytes().all(|byte| byte == b' ') {
            return Err("could not determine the root mapping indentation".into());
        }
    }
    Ok((
        header.len()..header.len(),
        format!("{indent}tags: {flow}{newline}"),
    ))
}

fn replace_list(
    header: &str,
    range: Range<usize>,
    flow: String,
) -> Result<(Range<usize>, String), String> {
    if header[range.start..].starts_with('[') && header[range.end..].starts_with(']') {
        let old = &header[range.clone()];
        if old.contains(['\r', '\n']) && old.contains('#') {
            return Err("multiline flow tags may contain comments; edit them manually".into());
        }
        return Ok((range.start..range.end + 1, flow));
    }
    // The YAML parser marks an indentationless list after its first dash.
    let line = line_start(header, range.start);
    let first = &header[line..];
    let start = header.len() - first.trim_start_matches(' ').len();
    if !header[start..].starts_with('-') || start > range.start {
        return Err("could not locate the tags sequence safely".into());
    }
    let mut end = line_start(header, range.end);
    while end > start {
        let line_end = header[..end].trim_end_matches(['\r', '\n']).len();
        let line = &header[line_start(header, line_end)..line_end];
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            end = line_start(header, line_end);
            continue;
        }
        let old = &header[start..line_end];
        if old
            .as_bytes()
            .windows(2)
            .any(|pair| matches!(pair[0], b' ' | b'\t' | b'\n' | b'\r') && pair[1] == b'#')
        {
            return Err("block tags may contain comments; edit them manually".into());
        }
        // Also handles indentationless lists: flow continuation needs
        // indentation beyond the mapping's key.
        let end = start + old.trim_end_matches([' ', '\t']).len();
        return Ok((start..end, format!("  {flow}")));
    }
    Err("could not locate the end of the block tags sequence".into())
}

fn line_start(header: &str, offset: usize) -> usize {
    header[..offset].rfind('\n').map_or(0, |index| index + 1)
}

fn flow_list(tags: &[String]) -> String {
    let mut flow = String::from("[");
    for (index, tag) in tags.iter().enumerate() {
        if index != 0 {
            flow.push_str(", ");
        }
        flow.push('"');
        for character in tag.chars() {
            match character {
                '"' => flow.push_str("\\\""),
                '\\' => flow.push_str("\\\\"),
                '\n' => flow.push_str("\\n"),
                '\r' => flow.push_str("\\r"),
                '\t' => flow.push_str("\\t"),
                '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}' => {
                    write!(&mut flow, "\\u{:04x}", u32::from(character)).unwrap();
                }
                control if control.is_control() => {
                    write!(&mut flow, "\\u{:04x}", u32::from(control)).unwrap();
                }
                _ => flow.push(character),
            }
        }
        flow.push('"');
    }
    flow.push(']');
    flow
}

/// Exact, case-sensitive predicates. An empty filter matches every document.
#[derive(Debug, Default)]
pub struct Filter<'a> {
    pub all: &'a [&'a str],
    pub any: &'a [&'a str],
    pub exclude: &'a [&'a str],
}

impl Filter<'_> {
    pub fn matches(&self, tags: &[impl AsRef<str>]) -> bool {
        let contains = |label: &&str| tags.iter().any(|tag| tag.as_ref() == *label);
        !self.exclude.iter().any(contains)
            && self.all.iter().all(contains)
            && (self.any.is_empty() || self.any.iter().any(contains))
    }
}
