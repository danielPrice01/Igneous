//! Explicit document links and backlinks.

#[cfg(any(target_os = "linux", target_os = "macos"))]
pub(crate) mod rewrite;

use std::collections::{BTreeMap, BTreeSet};
use std::{io, ops::Range, path::Path};

use crate::index::{portable_path, MAX_DOCUMENT_BYTES};
use crate::workspace::{read_document, Workspace};
use cap_std::fs::Dir;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Problem {
    InvalidDestination,
    EscapesWorkspace,
    MissingNote,
    AmbiguousNote,
    MissingHeading,
    AmbiguousHeading,
}

impl Problem {
    /// Stable machine-readable name shared by link diagnostics and navigation.
    pub fn code(self) -> &'static str {
        match self {
            Self::InvalidDestination => "invalid_destination",
            Self::EscapesWorkspace => "escapes_workspace",
            Self::MissingNote => "missing_note",
            Self::AmbiguousNote => "ambiguous_note",
            Self::MissingHeading => "missing_heading",
            Self::AmbiguousHeading => "ambiguous_heading",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: String,
    pub heading_line: Option<usize>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Link {
    pub source: String,
    pub line: usize,
    pub destination: String,
    pub target: Result<Target, Problem>,
}

/// Impact of a proposed rename on a local reference, without rewriting any source.
pub struct RenameImpact {
    pub source: String,
    pub line: usize,
    pub destination: String,
    pub before: Result<Target, Problem>,
    pub after: Result<Target, Problem>,
}

/// Result of resolving a cursor position in a saved Markdown note.
#[derive(Debug, PartialEq, Eq)]
pub enum CursorLink {
    /// No local document link covers that position.
    None,
    /// A local link was found but could not be resolved.
    Unresolved(Problem),
    /// The exact source and (for a heading in another note) target text let
    /// the editor check its buffers before using the resolved positions.
    Resolved {
        source_text: String,
        target: Target,
        target_text: Option<String>,
    },
}

/// Resolve the link at a one-based source line and zero-based UTF-8 byte
/// column against the current workspace, without following symlinks.
pub fn at_cursor(
    workspace: &Workspace,
    source: &str,
    line: usize,
    column: usize,
) -> io::Result<CursorLink> {
    let root = workspace.open()?;
    let relative_paths = navigation_paths(workspace, &root)?;
    let paths = NotePaths::new(relative_paths.iter().map(String::as_str));
    if !paths.exact.contains(source) {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "source is not a workspace note",
        ));
    }
    let source_text = read_note(&root, source)?;
    let (parsed, cursor_byte) =
        ParsedNote::parse_with_cursor(source_text.as_bytes(), Some((line, column)));
    let Some(reference) =
        cursor_byte.and_then(|cursor| parsed.links.iter().find(|link| link.span.contains(&cursor)))
    else {
        return Ok(CursorLink::None);
    };
    let destination = match destination(source, &reference.text, reference.wiki) {
        Ok(Some(destination)) => destination,
        Ok(None) => return Ok(CursorLink::None),
        Err(problem) => return Ok(CursorLink::Unresolved(problem)),
    };
    let path = match destination.resolve_path(&paths) {
        Ok(path) => path,
        Err(problem) => return Ok(CursorLink::Unresolved(problem)),
    };
    let target_text = (path != source && destination.fragment.is_some())
        .then(|| read_note(&root, path))
        .transpose()?;
    let heading_line = match &target_text {
        Some(text) => destination.heading_line(&ParsedNote::parse(text.as_bytes())),
        None => destination.heading_line(&parsed),
    };
    match heading_line {
        Ok(heading_line) => Ok(CursorLink::Resolved {
            source_text,
            target: Target {
                path: path.into(),
                heading_line,
            },
            target_text,
        }),
        Err(problem) => Ok(CursorLink::Unresolved(problem)),
    }
}

pub(crate) struct HeadingIds {
    pub(crate) path: String,
    pub(crate) ids: Vec<String>,
}

pub(crate) fn heading_ids(
    workspace: &Workspace,
    source: &str,
    target: &str,
    wiki: bool,
) -> io::Result<Option<HeadingIds>> {
    let root = workspace.open()?;
    let relative_paths = navigation_paths(workspace, &root)?;
    let paths = NotePaths::new(relative_paths.iter().map(String::as_str));
    if !paths.exact.contains(source) || target.contains('#') {
        return Ok(None);
    }
    // Use the same Markdown parser as navigation so escapes and character
    // references in a typed destination are interpreted identically.
    let link = if wiki {
        format!("[[{target}#]]")
    } else {
        format!("[link]({target}#)")
    };
    let parsed = ParsedNote::parse(link.as_bytes());
    let [reference] = parsed.links.as_slice() else {
        return Ok(None);
    };
    let has_single_delimiter = reference
        .text
        .strip_suffix('#')
        .is_some_and(|base| !base.contains('#'));
    if reference.span != (0..link.len()) || reference.wiki != wiki || !has_single_delimiter {
        return Ok(None);
    }
    let Ok(Some(destination)) = destination(source, &reference.text, wiki) else {
        return Ok(None);
    };
    let Ok(path) = destination.resolve_path(&paths) else {
        return Ok(None);
    };
    let text = read_note(&root, path)?;
    let mut ids: Vec<_> = ParsedNote::parse(text.as_bytes())
        .heading_ids
        .into_iter()
        .filter_map(|(id, line)| {
            let line = line.ok()?;
            (!id.is_empty()).then_some((line, id))
        })
        .collect();
    ids.sort_unstable();
    Ok(Some(HeadingIds {
        path: path.into(),
        ids: ids.into_iter().map(|(_, id)| id).collect(),
    }))
}

fn navigation_paths(workspace: &Workspace, root: &Dir) -> io::Result<Vec<String>> {
    let discovered = workspace.discover_from(root, &[], true)?;
    Ok(discovered
        .paths
        .iter()
        .map(|path| portable_path(path))
        .collect())
}

fn read_note(root: &Dir, relative: &str) -> io::Result<String> {
    let bytes = read_document(root, Path::new(relative), MAX_DOCUMENT_BYTES)?;
    if bytes.len() as u64 > MAX_DOCUMENT_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "note exceeds 8 MiB",
        ));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "note must be valid UTF-8"))?;
    if text.contains('\r')
        && text.split_inclusive('\n').any(|line| {
            line.strip_suffix("\r\n")
                .map_or_else(|| line.contains(['\r', '\n']), |line| line.contains('\r'))
        })
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unsupported line endings; link navigation requires uniform LF or CRLF",
        ));
    }
    Ok(text)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Links {
    outgoing: BTreeMap<String, Vec<Link>>,
    incoming: BTreeMap<String, Vec<String>>,
}

impl Links {
    pub fn outgoing(&self, path: &str) -> &[Link] {
        self.outgoing.get(path).map_or(&[], Vec::as_slice)
    }

    pub fn backlinks(&self, path: &str) -> &[String] {
        self.incoming.get(path).map_or(&[], Vec::as_slice)
    }

    pub(crate) fn build(notes: &BTreeMap<String, ParsedNote>) -> Self {
        let paths = NotePaths::new(notes.keys().map(String::as_str));
        let mut outgoing = BTreeMap::<_, Vec<_>>::new();
        let mut incoming = BTreeMap::<_, BTreeSet<_>>::new();
        for (source, note) in notes {
            for link in &note.links {
                let target = match destination(source, &link.text, link.wiki) {
                    Ok(Some(destination)) => destination.resolve_path(&paths).and_then(|path| {
                        Ok(Target {
                            path: path.into(),
                            heading_line: destination.heading_line(&notes[path])?,
                        })
                    }),
                    Ok(None) => continue,
                    Err(problem) => Err(problem),
                };
                if let Ok(target) = &target {
                    incoming
                        .entry(target.path.clone())
                        .or_default()
                        .insert(source.clone());
                }
                outgoing.entry(source.clone()).or_default().push(Link {
                    source: source.clone(),
                    line: link.line,
                    destination: link.text.clone(),
                    target,
                });
            }
        }
        let incoming = incoming
            .into_iter()
            .map(|(target, sources)| (target, sources.into_iter().collect()))
            .collect();
        Self { outgoing, incoming }
    }
}

#[derive(Default)]
pub(crate) struct ParsedNote {
    heading_ids: BTreeMap<String, Result<usize, Problem>>,
    heading_text: BTreeMap<String, Result<usize, Problem>>,
    links: Vec<Reference>,
}

struct Heading {
    text: String,
    id: String,
    explicit: bool,
    line: usize,
}

struct Reference {
    text: String,
    wiki: bool,
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    inline: bool,
    line: usize,
    span: Range<usize>,
}

impl ParsedNote {
    pub(crate) fn parse(bytes: &[u8]) -> Self {
        Self::parse_with_cursor(bytes, None).0
    }

    fn parse_with_cursor(bytes: &[u8], cursor: Option<(usize, usize)>) -> (Self, Option<usize>) {
        let Ok((header, body)) = crate::frontmatter::split(bytes) else {
            return (Self::default(), None);
        };
        let offset = header.map_or(0, |header| {
            header.bytes().filter(|&byte| byte == b'\n').count() + 2
        });
        let mut line_starts = vec![0];
        let mut previous_cr = false;
        for (index, byte) in body.bytes().enumerate() {
            if byte == b'\n' && previous_cr {
                *line_starts.last_mut().expect("CR added a line start") = index + 1;
            } else if matches!(byte, b'\r' | b'\n') {
                line_starts.push(index + 1);
            }
            previous_cr = byte == b'\r';
        }
        let mut note = Self::default();
        let mut headings = Vec::new();
        let mut heading = None::<Heading>;
        let mut image_depth = 0;
        let options = Options::ENABLE_WIKILINKS | Options::ENABLE_HEADING_ATTRIBUTES;
        let cursor_byte = cursor.and_then(|(line, column)| {
            let row = line.checked_sub(offset + 1)?;
            let start = *line_starts.get(row)?;
            let end = line_starts.get(row + 1).copied().unwrap_or(body.len());
            let text = body[start..end].trim_end_matches(['\r', '\n']);
            (column < text.len()).then(|| start + column)
        });
        for (event, span) in Parser::new_ext(body, options).into_offset_iter() {
            let line = || offset + line_starts.partition_point(|&start| start <= span.start);
            match event {
                Event::Start(Tag::Heading { id, .. }) => {
                    heading = Some(Heading {
                        text: String::new(),
                        explicit: id.is_some(),
                        id: id.map_or_else(String::new, |id| id.into_string()),
                        line: line(),
                    });
                }
                Event::End(TagEnd::Heading(_)) => headings.extend(heading.take()),
                Event::Start(Tag::Image { .. }) => image_depth += 1,
                Event::End(TagEnd::Image) => image_depth -= 1,
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    ..
                }) if image_depth == 0 => {
                    note.links.push(Reference {
                        text: dest_url.into_string(),
                        #[cfg(any(target_os = "linux", target_os = "macos"))]
                        inline: link_type == LinkType::Inline,
                        wiki: matches!(link_type, LinkType::WikiLink { .. }),
                        line: line(),
                        span,
                    });
                }
                Event::Text(text) | Event::Code(text) => {
                    if let Some(heading) = &mut heading {
                        heading.text.push_str(&text);
                    }
                }
                Event::SoftBreak | Event::HardBreak => {
                    if let Some(heading) = &mut heading {
                        heading.text.push(' ');
                    }
                }
                _ => {}
            }
        }
        let mut used: BTreeSet<_> = headings
            .iter()
            .filter(|heading| heading.explicit)
            .map(|heading| heading.id.clone())
            .collect();
        let mut suffixes = BTreeMap::<_, usize>::new();
        for heading in headings.iter_mut().filter(|heading| !heading.explicit) {
            let base = heading
                .text
                .split_whitespace()
                .map(|word| {
                    word.chars()
                        .flat_map(char::to_lowercase)
                        .filter(|&character| {
                            character.is_alphanumeric()
                                || matches!(character, '_' | '-')
                                || crate::unicode_marks::is_mark(character)
                        })
                        .collect::<String>()
                })
                .filter(|word| !word.is_empty())
                .collect::<Vec<_>>()
                .join("-");
            let suffix = suffixes.entry(base.clone()).or_default();
            let mut id = if *suffix == 0 {
                base.clone()
            } else {
                format!("{base}-{suffix}")
            };
            while !used.insert(id.clone()) {
                *suffix += 1;
                id = format!("{base}-{suffix}");
            }
            heading.id = id;
        }
        for heading in headings {
            add_heading(&mut note.heading_ids, heading.id, heading.line);
            add_heading(&mut note.heading_text, heading.text, heading.line);
        }
        (note, cursor_byte)
    }
}

fn add_heading(index: &mut BTreeMap<String, Result<usize, Problem>>, key: String, line: usize) {
    index
        .entry(key)
        .and_modify(|entry| *entry = Err(Problem::AmbiguousHeading))
        .or_insert(Ok(line));
}

struct NotePaths<'a> {
    exact: BTreeSet<&'a str>,
    paths_by_stem: BTreeMap<&'a str, Vec<&'a str>>,
    stems: BTreeMap<&'a str, Vec<&'a str>>,
}

impl<'a> NotePaths<'a> {
    fn new(paths: impl Iterator<Item = &'a str>) -> Self {
        let mut exact = BTreeSet::new();
        let mut paths_by_stem = BTreeMap::<_, Vec<_>>::new();
        let mut stems = BTreeMap::<_, Vec<_>>::new();
        for path in paths {
            exact.insert(path);
            let stem_path = path.rsplit_once('.').map_or(path, |(stem, _)| stem);
            paths_by_stem.entry(stem_path).or_default().push(path);
            stems.entry(file_name(stem_path)).or_default().push(path);
        }
        Self {
            exact,
            paths_by_stem,
            stems,
        }
    }
}

struct Destination {
    path: String,
    fragment: Option<String>,
    wiki: bool,
    bare_wiki: bool,
}

impl Destination {
    fn resolve_path<'a>(&self, paths: &NotePaths<'a>) -> Result<&'a str, Problem> {
        if let Some(&path) = paths.exact.get(self.path.as_str()) {
            Ok(path)
        } else if self.wiki && !is_markdown(&self.path) {
            let candidates = paths.paths_by_stem.get(self.path.as_str()).or_else(|| {
                self.bare_wiki
                    .then(|| paths.stems.get(file_name(&self.path)))
                    .flatten()
            });
            match candidates.map(Vec::as_slice) {
                Some([path]) => Ok(path),
                Some(_) => Err(Problem::AmbiguousNote),
                None => Err(Problem::MissingNote),
            }
        } else if self.bare_wiki {
            let (stem, _) = file_name(&self.path)
                .rsplit_once('.')
                .expect("Markdown extension");
            let mut candidates = paths
                .stems
                .get(stem)
                .into_iter()
                .flatten()
                .filter(|path| file_name(path) == file_name(&self.path));
            let path = candidates.next().ok_or(Problem::MissingNote)?;
            if candidates.next().is_some() {
                return Err(Problem::AmbiguousNote);
            }
            Ok(path)
        } else {
            Err(Problem::MissingNote)
        }
    }

    fn heading_line(&self, note: &ParsedNote) -> Result<Option<usize>, Problem> {
        self.fragment
            .as_deref()
            .map(|fragment| {
                note.heading_ids
                    .get(fragment)
                    .or_else(|| self.wiki.then(|| note.heading_text.get(fragment)).flatten())
                    .copied()
                    .unwrap_or(Err(Problem::MissingHeading))
            })
            .transpose()
    }
}

fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn is_markdown(path: &str) -> bool {
    file_name(path)
        .rsplit_once('.')
        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("md"))
}

fn destination(source: &str, text: &str, wiki: bool) -> Result<Option<Destination>, Problem> {
    let (path, fragment) = text
        .split_once('#')
        .map_or((text, None), |(path, fragment)| (path, Some(fragment)));
    let path = if wiki {
        path
    } else {
        path.split('?').next().unwrap_or(path)
    };
    if path.starts_with("//") {
        return Ok(None);
    }
    if path.starts_with(['/', '\\'])
        || path.as_bytes().get(1) == Some(&b':')
            && path
                .as_bytes()
                .get(2)
                .is_some_and(|byte| matches!(byte, b'/' | b'\\'))
    {
        return Err(Problem::EscapesWorkspace);
    }
    if path.split_once(':').is_some_and(|(scheme, _)| {
        scheme
            .as_bytes()
            .first()
            .is_some_and(u8::is_ascii_alphabetic)
            && scheme
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'-' | b'.'))
    }) {
        return Ok(None);
    }
    let bare_wiki = wiki && !path.is_empty() && !path.contains('/');
    let normalized = if path.is_empty() {
        if fragment.is_none() {
            return Ok(None);
        }
        source.to_owned()
    } else {
        let mut parents: Vec<String> = source.split('/').map(str::to_owned).collect();
        parents.pop();
        let mut has_filename = false;
        for component in path.split('/') {
            let component = percent_decode(component)?;
            has_filename = false;
            match component.as_str() {
                "" | "." => {}
                ".." => {
                    parents.pop().ok_or(Problem::EscapesWorkspace)?;
                }
                _ if component.contains(['/', '\\', '\0']) => {
                    return Err(Problem::InvalidDestination)
                }
                _ => {
                    parents.push(component);
                    has_filename = true;
                }
            }
        }
        if !has_filename {
            return Ok(None);
        }
        parents.join("/")
    };
    if !wiki && !is_markdown(&normalized) {
        return Ok(None);
    }
    let fragment = fragment
        .filter(|fragment| !fragment.is_empty())
        .map(percent_decode)
        .transpose()?;
    Ok(Some(Destination {
        path: normalized,
        fragment,
        wiki,
        bare_wiki,
    }))
}

pub(crate) fn percent_decode(text: &str) -> Result<String, Problem> {
    let mut bytes = text.bytes();
    let mut result = Vec::with_capacity(text.len());
    while let Some(byte) = bytes.next() {
        let mut digit = || {
            bytes
                .next()
                .and_then(|byte| char::from(byte).to_digit(16))
                .ok_or(Problem::InvalidDestination)
        };
        result.push(if byte == b'%' {
            (digit()? * 16 + digit()?) as u8
        } else {
            byte
        });
    }
    String::from_utf8(result).map_err(|_| Problem::InvalidDestination)
}
