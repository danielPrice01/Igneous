//! Restricted destination-only rewrites for reviewed, root-level renames.
use super::{destination, Links, ParsedNote};
use std::{collections::BTreeMap, io};

pub(crate) fn rewrite(
    notes: &BTreeMap<String, Vec<u8>>,
    from: &str,
    to: &str,
    preview: &mut Vec<String>,
) -> io::Result<BTreeMap<String, Vec<u8>>> {
    let parsed: BTreeMap<_, _> = notes
        .iter()
        .map(|(name, bytes)| (name.clone(), ParsedNote::parse(bytes)))
        .collect();
    let links = Links::build(&parsed);
    let mut result = BTreeMap::new();
    let mut projected = BTreeMap::new();
    let unsupported = || {
        io::Error::other("unsupported link syntax or unresolved destination; inspect rename-plan")
    };
    for (name, bytes) in notes {
        let source = &parsed[name];
        let mut resolved = links.outgoing(name).iter();
        let (_, body) = crate::frontmatter::split(bytes)
            .map_err(|_| io::Error::other("invalid note framing"))?;
        let base = bytes.len() - body.len();
        let mut output = Vec::new();
        let mut cursor = 0;
        for link in &source.links {
            if destination(name, &link.text, link.wiki)
                .map_err(|_| unsupported())?
                .is_none()
            {
                continue;
            }
            let target = resolved
                .next()
                .ok_or_else(unsupported)?
                .target
                .as_ref()
                .map_err(|_| unsupported())?;
            if target.path != from || link.text.starts_with('#') {
                continue;
            }
            let raw = body.get(link.span.clone()).ok_or_else(unsupported)?;
            let end = if link.wiki && raw == format!("[[{}]]", link.text) {
                base + link.span.end - 2
            } else if link.inline && raw.ends_with(&format!("]({})", link.text)) {
                base + link.span.end - 1
            } else {
                return Err(unsupported());
            };
            let start = end - link.text.len();
            let path = link.text.split('#').next().ok_or_else(unsupported)?;
            let replacement = if path == from {
                to
            } else if link.wiki && Some(path) == from.strip_suffix(".md") {
                to.strip_suffix(".md").ok_or_else(unsupported)?
            } else {
                return Err(unsupported());
            };
            if start < cursor || link.text.len() > 256 || preview.len() >= 256 {
                return Err(unsupported());
            }
            output.extend_from_slice(&bytes[cursor..start]);
            output.extend_from_slice(replacement.as_bytes());
            cursor = start + path.len();
            preview.push(format!(
                "{}:{} {} -> {}{}",
                name,
                link.line,
                link.text,
                replacement,
                &link.text[path.len()..]
            ));
        }
        output.extend_from_slice(&bytes[cursor..]);
        let new_note = ParsedNote::parse(&output);
        if new_note.heading_ids != source.heading_ids
            || new_note.heading_text != source.heading_text
        {
            return Err(io::Error::other("rename would change a heading"));
        }
        projected.insert(if name == from { to } else { name }.to_owned(), new_note);
        if name == from || output != *bytes {
            result.insert(name.clone(), output);
        }
    }
    // Reparse all edited text and prove that every destination still resolves
    // to the same logical note and heading, including unrelated wiki links.
    let future = Links::build(&projected);
    for name in notes.keys() {
        let before = links.outgoing(name);
        let after = future.outgoing(if name == from { to } else { name });
        if before.len() != after.len() {
            return Err(unsupported());
        }
        for (old, new) in before.iter().zip(after) {
            let old = old.target.as_ref().map_err(|_| unsupported())?;
            let new = new.target.as_ref().map_err(|_| unsupported())?;
            let expected = if old.path == from { to } else { &old.path };
            if new.path != expected || old.heading_line != new.heading_line {
                return Err(unsupported());
            }
        }
    }
    Ok(result)
}
