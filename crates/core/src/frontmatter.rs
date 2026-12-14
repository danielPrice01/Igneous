//! Frontmatter boundaries, independent of YAML decoding.

/// Reasons a source document's frontmatter could not be extracted.
#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    /// The first invalid UTF-8 sequence starts at this zero-based byte offset.
    InvalidUtf8(usize),
    /// The document opens frontmatter but has no closing fence.
    Unterminated,
    /// Bytes between the fences exceed the supported header size.
    TooLarge,
}

const MAX_HEADER_BYTES: usize = 64 * 1024;

/// Return the borrowed bytes between exact fences, preserving line endings.
///
/// `None` denotes an ordinary Markdown file without frontmatter. This step
/// validates UTF-8 but does not interpret YAML.
pub fn extract(source: &[u8]) -> Result<Option<&str>, Error> {
    Ok(split(source)?.0)
}

pub(crate) fn split(source: &[u8]) -> Result<(Option<&str>, &str), Error> {
    let text =
        std::str::from_utf8(source).map_err(|error| Error::InvalidUtf8(error.valid_up_to()))?;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    let opening = match lines.next() {
        Some(line) if is_fence(line) => line,
        _ => return Ok((None, text)),
    };
    let start = opening.len();
    let mut end = start;
    for line in lines {
        if is_fence(line) {
            return Ok((Some(&text[start..end]), &text[end + line.len()..]));
        }
        end += line.len();
        if end - start > MAX_HEADER_BYTES {
            return Err(Error::TooLarge);
        }
    }
    Err(Error::Unterminated)
}

fn is_fence(line: &str) -> bool {
    matches!(line, "---\n" | "---\r\n" | "---")
}
