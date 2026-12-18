//! Decode the portable YAML subset used by note frontmatter.

use std::collections::BTreeMap;
use std::ops::Range;
use std::str::Chars;
use yaml_rust2::parser::{Event, Parser};
use yaml_rust2::scanner::{Marker, TScalarStyle};

use crate::frontmatter;

const MAX_DEPTH: usize = 32;
const MAX_EVENTS: usize = 16_384;

/// A mapping of portable, string-keyed YAML values.
pub type Metadata = BTreeMap<String, Value>;

/// A JSON-compatible value from a note's YAML frontmatter.
#[derive(Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Integer(i64),
    Float(f64),
    String(String),
    Sequence(Vec<Value>),
    Mapping(Metadata),
}

#[derive(Debug, Eq, PartialEq)]
pub struct Diagnostic {
    pub code: &'static str,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

/// Read a UTF-8 note's metadata without changing the source.
///
/// Diagnostics use a one-based source line and UTF-8 byte column.
pub fn parse(source: &[u8]) -> Result<Metadata, Diagnostic> {
    let Some(header) = extract_header(source)? else {
        return Ok(Metadata::new());
    };
    parse_header(header).map(|(metadata, _)| metadata)
}

pub(crate) fn extract_header(source: &[u8]) -> Result<Option<&str>, Diagnostic> {
    frontmatter::extract(source).map_err(|error| framing_error(source, error))
}

#[derive(Default)]
pub(crate) struct Layout {
    pub root: Option<usize>,
    pub first_key: Option<usize>,
    pub document_end: Option<usize>,
    pub tags: Option<Range<usize>>,
}

pub(crate) fn parse_header(header: &str) -> Result<(Metadata, Layout), Diagnostic> {
    let mut reader = Reader {
        header,
        line_starts: yaml_line_starts(header)?,
        parser: Parser::new_from_str(header),
        remaining: MAX_EVENTS,
        tags: None,
        first_key: None,
        sequence_end: None,
    };
    reader.next()?; // Stream start.
    let (document, mark) = reader.next()?;
    if document == Event::StreamEnd {
        return Ok((Metadata::new(), Layout::default()));
    }
    if document != Event::DocumentStart {
        return Err(reader.error(mark, "invalid_yaml", "expected one YAML document"));
    }
    let (root, mark) = reader.next()?;
    let root_start = reader.offset(mark);
    let metadata = match reader.value(root, mark, 0)? {
        Value::Mapping(mapping) => mapping,
        _ => return Err(reader.error(mark, "invalid_metadata", "frontmatter must be a mapping")),
    };
    let (end, mark) = reader.next()?;
    if end != Event::DocumentEnd {
        return Err(reader.error(mark, "invalid_yaml", "expected end of YAML document"));
    }
    let end_offset = reader.offset(mark);
    let document_end = header[end_offset..]
        .starts_with("...")
        .then_some(end_offset);
    let (end, mark) = reader.next()?;
    if end != Event::StreamEnd {
        return Err(reader.error(mark, "invalid_yaml", "only one YAML document is allowed"));
    }
    let layout = Layout {
        root: Some(root_start),
        first_key: reader.first_key.map(|mark| reader.offset(mark)),
        document_end,
        tags: reader
            .tags
            .map(|(start, end)| reader.offset(start)..reader.offset(end)),
    };
    Ok((metadata, layout))
}

struct Reader<'a> {
    header: &'a str,
    line_starts: Vec<usize>,
    parser: Parser<Chars<'a>>,
    remaining: usize,
    tags: Option<(Marker, Marker)>,
    first_key: Option<Marker>,
    sequence_end: Option<Marker>,
}

impl Reader<'_> {
    fn next(&mut self) -> Result<(Event, Marker), Diagnostic> {
        let (event, mark) = self
            .parser
            .next_token()
            .map_err(|error| self.error(*error.marker(), "invalid_yaml", error.info()))?;
        if self.remaining == 0 {
            return Err(self.error(mark, "yaml_limit", "too many YAML events"));
        }
        self.remaining -= 1;
        Ok((event, mark))
    }

    fn value(&mut self, event: Event, mark: Marker, depth: usize) -> Result<Value, Diagnostic> {
        if depth > MAX_DEPTH {
            return Err(self.error(mark, "yaml_limit", "YAML nesting exceeds 32 levels"));
        }
        match event {
            Event::Scalar(text, style, 0, None) => {
                scalar(text, style).map_err(|message| self.error(mark, "invalid_number", message))
            }
            Event::SequenceStart(0, None) => {
                let mut items = Vec::new();
                loop {
                    let (event, mark) = self.next()?;
                    if event == Event::SequenceEnd {
                        if depth == 1 {
                            self.sequence_end = Some(mark);
                        }
                        return Ok(Value::Sequence(items));
                    }
                    items.push(self.value(event, mark, depth + 1)?);
                }
            }
            Event::MappingStart(0, None) => {
                let mut map = Metadata::new();
                loop {
                    let (event, key_mark) = self.next()?;
                    if event == Event::MappingEnd {
                        return Ok(Value::Mapping(map));
                    }
                    if depth == 0 && map.is_empty() {
                        self.first_key = Some(key_mark);
                    }
                    let key = match event {
                        Event::Scalar(ref text, TScalarStyle::Plain, 0, None) if text == "<<" => {
                            return Err(self.error(
                                key_mark,
                                "unsupported_yaml",
                                "merge keys are unsupported",
                            ));
                        }
                        Event::Scalar(..) | Event::Alias(_) => {
                            match self.value(event, key_mark, depth + 1)? {
                                Value::String(key) => key,
                                _ => {
                                    return Err(self.error(
                                        key_mark,
                                        "invalid_key",
                                        "mapping keys must be strings",
                                    ))
                                }
                            }
                        }
                        _ => {
                            return Err(self.error(
                                key_mark,
                                "invalid_key",
                                "mapping keys must be strings",
                            ))
                        }
                    };
                    match map.entry(key) {
                        std::collections::btree_map::Entry::Occupied(entry) => {
                            return Err(self.error(
                                key_mark,
                                "duplicate_key",
                                format!("duplicate mapping key: {}", entry.key()),
                            ));
                        }
                        std::collections::btree_map::Entry::Vacant(entry) => {
                            let (event, mark) = self.next()?;
                            let value = self.value(event, mark, depth + 1)?;
                            if depth == 0 && entry.key() == "tags" {
                                if let Some(end) = self
                                    .sequence_end
                                    .filter(|_| matches!(value, Value::Sequence(_)))
                                {
                                    self.tags = Some((mark, end));
                                }
                            }
                            entry.insert(value);
                        }
                    }
                }
            }
            Event::Alias(_)
            | Event::Scalar(..)
            | Event::SequenceStart(..)
            | Event::MappingStart(..) => Err(self.error(
                mark,
                "unsupported_yaml",
                "aliases, anchors and explicit tags are unsupported",
            )),
            _ => Err(self.error(mark, "invalid_yaml", "expected a YAML value")),
        }
    }

    fn offset(&self, mark: Marker) -> usize {
        self.header
            .char_indices()
            .nth(mark.index())
            .map_or(self.header.len(), |(offset, _)| offset)
    }

    fn error(&self, mark: Marker, code: &'static str, message: impl Into<String>) -> Diagnostic {
        let column = self
            .line_starts
            .get(mark.line().saturating_sub(1))
            .map_or(1, |&start| {
                self.header[start..]
                    .chars()
                    .take_while(|character| !matches!(character, '\r' | '\n'))
                    .take(mark.col())
                    .map(char::len_utf8)
                    .sum::<usize>()
                    + 1
            });
        Diagnostic {
            code,
            line: mark.line() + 1,
            column,
            message: message.into(),
        }
    }
}

fn yaml_line_starts(header: &str) -> Result<Vec<usize>, Diagnostic> {
    let mut starts = vec![0];
    let mut chars = header.char_indices().peekable();
    while let Some((offset, character)) = chars.next() {
        match character {
            '\r' | '\n' => {
                let crlf = character == '\r' && chars.next_if(|&(_, next)| next == '\n').is_some();
                starts.push(offset + 1 + usize::from(crlf));
            }
            // YAML's printable raw character set. In particular, the scanner
            // treats NUL as EOF, so reject it before it can truncate the header.
            '\t'
            | ' '..='~'
            | '\u{85}'
            | '\u{a0}'..='\u{d7ff}'
            | '\u{e000}'..='\u{fffd}'
            | '\u{10000}'..='\u{10ffff}' => {}
            _ => {
                return Err(Diagnostic {
                    code: "invalid_yaml",
                    line: starts.len() + 1,
                    column: offset - starts[starts.len() - 1] + 1,
                    message: "raw character is not permitted in YAML".into(),
                });
            }
        }
    }
    Ok(starts)
}

fn scalar(text: String, style: TScalarStyle) -> Result<Value, &'static str> {
    if style != TScalarStyle::Plain {
        return Ok(Value::String(text));
    }
    match text.as_str() {
        "" | "~" | "null" | "Null" | "NULL" => return Ok(Value::Null),
        "true" | "True" | "TRUE" => return Ok(Value::Bool(true)),
        "false" | "False" | "FALSE" => return Ok(Value::Bool(false)),
        _ => {}
    }

    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(&text);
    if !unsigned.is_empty() && unsigned.bytes().all(|byte| byte.is_ascii_digit()) {
        return text
            .parse::<i64>()
            .map(Value::Integer)
            .map_err(|_| "integer is outside the signed 64-bit range");
    }
    for (prefix, radix) in [("0x", 16), ("0o", 8)] {
        if let Some(digits) = text.strip_prefix(prefix) {
            if !digits.is_empty() && digits.chars().all(|digit| digit.is_digit(radix)) {
                return i64::from_str_radix(digits, radix)
                    .map(Value::Integer)
                    .map_err(|_| "integer is outside the signed 64-bit range");
            }
        }
    }
    if matches!(unsigned, ".inf" | ".Inf" | ".INF")
        || matches!(text.as_str(), ".nan" | ".NaN" | ".NAN")
    {
        return Err("nonfinite YAML numbers are unsupported");
    }
    if text.contains(['.', 'e', 'E']) {
        if let Ok(number) = text.parse::<f64>() {
            return if number.is_finite() {
                Ok(Value::Float(number))
            } else {
                Err("floating-point number is outside the finite range")
            };
        }
    }
    Ok(Value::String(text))
}

fn framing_error(source: &[u8], error: frontmatter::Error) -> Diagnostic {
    let (code, line, column, message) = match error {
        frontmatter::Error::InvalidUtf8(offset) => {
            let mut line = 1;
            let mut start = 0;
            for (index, byte) in source[..offset].iter().enumerate() {
                match byte {
                    b'\r' => {
                        line += 1;
                        start = index + 1;
                    }
                    b'\n' => {
                        line += usize::from(index == 0 || source[index - 1] != b'\r');
                        start = index + 1;
                    }
                    _ => {}
                }
            }
            (
                "invalid_utf8",
                line,
                offset - start + 1,
                "note must be encoded as UTF-8",
            )
        }
        frontmatter::Error::Unterminated => (
            "unterminated_frontmatter",
            1,
            1,
            "frontmatter is missing its closing fence",
        ),
        frontmatter::Error::TooLarge => ("frontmatter_limit", 1, 1, "frontmatter exceeds 64 KiB"),
    };
    Diagnostic {
        code,
        line,
        column,
        message: message.into(),
    }
}
