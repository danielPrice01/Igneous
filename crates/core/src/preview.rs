//! Source-aligned Markdown preview hints and bounded local attachment reads.
use crate::{
    frontmatter,
    links::percent_decode,
    workspace::{read_document, Workspace},
};
use pulldown_cmark::{Event, Options, Parser, Tag};
use std::path::Path;

/// Presentation hint for a single source row.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    #[default]
    Text,
    Metadata,
    Heading,
    Code,
    Table,
    Math,
}

/// Image destinations are untrusted and must be resolved through [png].
pub struct Preview {
    pub rows: Vec<Block>,
    /// One-based source line and original Markdown destination.
    pub images: Vec<(usize, String)>,
}

/// Preserve the caller's text verbatim and identify recognized Markdown spans.
pub fn analyze(source: &str) -> Preview {
    let mut view = Preview {
        rows: vec![Block::Text; source.lines().count()],
        images: Vec::new(),
    };
    let Ok((_, body)) = frontmatter::split(source.as_bytes()) else {
        return view;
    };
    let first = view.rows.len() - body.lines().count();
    view.rows[..first].fill(Block::Metadata);
    let starts: Vec<_> = std::iter::once(0)
        .chain(body.match_indices('\n').map(|(n, _)| n + 1))
        .collect();
    let row = |n| first + starts.partition_point(|&start| start <= n);
    for (event, range) in
        Parser::new_ext(body, Options::ENABLE_TABLES | Options::ENABLE_MATH).into_offset_iter()
    {
        let block = match event {
            Event::Start(Tag::Image { dest_url, .. }) => {
                view.images.push((row(range.start), dest_url.into_string()));
                continue;
            }
            Event::Start(Tag::Heading { .. }) => Block::Heading,
            Event::Start(Tag::Table(_)) => Block::Table,
            Event::Start(Tag::CodeBlock(_)) => Block::Code,
            Event::DisplayMath(_) | Event::InlineMath(_) => Block::Math,
            _ => continue,
        };
        if let Some(rows) = view
            .rows
            .get_mut(row(range.start) - 1..row(range.end.saturating_sub(1)))
        {
            for hint in rows {
                if *hint == Block::Text {
                    *hint = block;
                }
            }
        }
    }
    view
}

/// Resolve a relative Markdown image. Never pass a path or URL to a terminal.
/// The terminal performs PNG decoding. Limit the transfer and advertised size.
pub fn png(ws: &Workspace, note: &str, destination: &str) -> Option<Vec<u8>> {
    if !ws.portable_path(note) || destination.starts_with('/') || destination.contains(['?', '#']) {
        return None;
    }
    let mut parts: Vec<String> = note.split('/').map(str::to_owned).collect();
    parts.pop()?;
    for raw in destination.split('/') {
        let part = percent_decode(raw).ok()?;
        match part.as_str() {
            "." => continue,
            ".." => {
                parts.pop()?;
            }
            "" => return None,
            _ if part.contains('/') => return None,
            _ => parts.push(part),
        }
    }
    let path = parts.join("/");
    let relative = Path::new(&path);
    if !ws.portable_path(&path) || !relative.extension()?.eq_ignore_ascii_case("png") {
        return None;
    }
    const LIMIT: u64 = 1024 * 1024;
    let bytes = read_document(&ws.open().ok()?, relative, LIMIT).ok()?;
    if bytes.len() as u64 > LIMIT
        || !bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
        || !bytes.ends_with(b"\0\0\0\0IEND\xaeB`\x82")
    {
        return None;
    }
    for offset in [16, 20] {
        let size = u32::from_be_bytes(bytes.get(offset..offset + 4)?.try_into().ok()?);
        if !(1..=4096).contains(&size) {
            return None;
        }
    }
    Some(bytes)
}

/// Resolve the first PNG on the one-based line of a saved Markdown note.
/// Return the exact source so the editor can reject stale buffer contents.
pub fn image_at(ws: &Workspace, note: &str, row: usize) -> Option<(String, Vec<u8>)> {
    if !ws.portable_path(note) || !Path::new(note).extension()?.eq_ignore_ascii_case("md") {
        return None;
    }
    const LIMIT: u64 = 256 * 1024;
    let bytes = read_document(&ws.open().ok()?, Path::new(note), LIMIT).ok()?;
    if bytes.len() as u64 > LIMIT {
        return None;
    }
    let source = String::from_utf8(bytes).ok()?;
    let (_, dest) = analyze(&source)
        .images
        .into_iter()
        .find(|(line, _)| *line == row)?;
    Some((source, png(ws, note, &dest)?))
}
