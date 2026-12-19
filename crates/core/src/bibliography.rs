//! Offline bibliography generation and literal BibTeX exchange.

use crate::metadata::{Metadata, Value};

const LIMIT: usize = 16 * 1024;
const ESCAPES: &[(char, &str)] = &[
    ('\\', r"\textbackslash{}"),
    ('^', r"\textasciicircum{}"),
    ('~', r"\textasciitilde{}"),
    // BibTeX counts braces even when preceded by a backslash.
    ('{', r"\textbraceleft{}"),
    ('}', r"\textbraceright{}"),
    ('#', r"\#"),
    ('$', r"\$"),
    ('%', r"\%"),
    ('&', r"\&"),
    ('_', r"\_"),
];

fn literal(value: &str) -> bool {
    !value.is_empty()
        && value.trim() == value
        && !value
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

fn author(value: &str) -> bool {
    literal(value)
        && !value
            .split_whitespace()
            .any(|part| part.eq_ignore_ascii_case("and"))
}

fn escape(value: &str, bibtex: bool) -> String {
    let mut text = String::new();
    for c in value.chars() {
        if bibtex {
            if let Some((_, code)) = ESCAPES.iter().find(|(ch, _)| *ch == c) {
                text.push_str(code);
                continue;
            }
        } else if c.is_ascii_punctuation() {
            text.push('\\');
        }
        text.push(c);
    }
    text
}

/// Render one explicitly verified record. Reject incomplete or ambiguous fields.
pub fn entry(metadata: &Metadata, number: usize, bibtex: bool) -> Option<String> {
    if metadata.get("citation_verified") != Some(&Value::Bool(true)) {
        return None;
    }
    let Value::Integer(year @ 1..=9999) = metadata.get("year")? else {
        return None;
    };
    let Value::Sequence(names) = metadata.get("authors")? else {
        return None;
    };
    if names.is_empty() {
        return None;
    }
    let authors = names
        .iter()
        .map(|name| match name {
            Value::String(text) if author(text) => Some(escape(text, bibtex)),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?
        .join(if bibtex { " and " } else { ", " });
    let Value::String(title) = metadata.get("title")? else {
        return None;
    };
    if !literal(title) {
        return None;
    }
    let title = escape(title, bibtex);
    let mut line = if bibtex {
        format!("@misc{{note{number}, title={{{title}}}, author={{{authors}}}, year={{{year}}}")
    } else {
        format!("- {authors} ({year}). {title}.")
    };
    for (key, field) in [("doi", "doi"), ("source_url", "url")] {
        if let Some(value) = metadata.get(key) {
            let Value::String(text) = value else {
                return None;
            };
            if !literal(text) {
                return None;
            }
            let value = escape(text, bibtex);
            if bibtex {
                line.push_str(&format!(", {field}={{{value}}}"));
            } else {
                line.push_str(&format!(" {field}: {value}"));
            }
        }
    }
    if bibtex {
        line.push('}');
    }
    (line.len() <= LIMIT).then_some(line)
}

fn braced(mut input: &str) -> Option<(String, &str)> {
    input = input.trim_start().strip_prefix('{')?;
    let mut text = String::new();
    while let Some(c) = input.chars().next() {
        if c == '}' {
            return literal(&text).then_some((text, &input[1..]));
        }
        if c == '\\' {
            let (ch, code) = ESCAPES.iter().find(|(_, code)| input.starts_with(code))?;
            text.push(*ch);
            input = &input[code.len()..];
        } else if ESCAPES.iter().any(|(ch, _)| *ch == c) {
            return None;
        } else {
            text.push(c);
            input = &input[c.len_utf8()..];
        }
    }
    None
}

/// Decode a single bounded @misc entry as unverified draft metadata.
/// Reject syntax outside the literal subset rather than interpreting TeX.
pub fn import(input: &str) -> Option<(&str, Metadata)> {
    if input.len() > LIMIT {
        return None;
    }
    let (key, mut rest) = input.trim().strip_prefix("@misc{")?.split_once(',')?;
    let key = key.trim();
    if key.is_empty()
        || !key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return None;
    }
    let mut fields = Metadata::new();
    loop {
        let (field, raw) = rest.split_once('=')?;
        let (text, tail) = braced(raw)?;
        let (name, value) = match field.trim() {
            "title" => ("title", Value::String(text)),
            "url" => ("source_url", Value::String(text)),
            "doi" => ("doi", Value::String(text)),
            "year" if text.bytes().all(|b| b.is_ascii_digit()) => {
                let year @ 1..=9999 = text.parse::<i64>().ok()? else {
                    return None;
                };
                ("year", Value::Integer(year))
            }
            "author" => {
                let mut names = Vec::new();
                for name in text.split(" and ") {
                    if !author(name) {
                        return None;
                    }
                    names.push(Value::String(name.to_owned()));
                }
                ("authors", Value::Sequence(names))
            }
            _ => return None,
        };
        if fields.insert(name.into(), value).is_some() {
            return None;
        }
        if tail.trim() == "}" {
            break;
        }
        rest = tail.trim_start().strip_prefix(',')?;
    }
    ["title", "authors", "year"]
        .iter()
        .all(|key| fields.contains_key(*key))
        .then_some((key, fields))
}
