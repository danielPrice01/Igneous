//! Explicit document links and backlinks.

use std::collections::{BTreeMap, BTreeSet};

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

#[derive(Debug, PartialEq, Eq)]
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
        let mut stems = BTreeMap::<_, Vec<_>>::new();
        let mut paths_by_stem = BTreeMap::<_, Vec<_>>::new();
        for path in notes.keys() {
            let stem_path = path
                .rsplit_once('.')
                .map_or(path.as_str(), |(stem, _)| stem);
            paths_by_stem
                .entry(stem_path)
                .or_default()
                .push(path.as_str());
            stems
                .entry(file_name(stem_path))
                .or_default()
                .push(path.as_str());
        }
        let mut outgoing = BTreeMap::<_, Vec<_>>::new();
        let mut incoming = BTreeMap::<_, BTreeSet<_>>::new();
        for (source, note) in notes {
            for link in &note.links {
                let target = match destination(source, link) {
                    Ok(Some(destination)) => destination.resolve(notes, &paths_by_stem, &stems),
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
    line: usize,
}

impl ParsedNote {
    pub(crate) fn parse(bytes: &[u8]) -> Self {
        let Ok((header, body)) = crate::frontmatter::split(bytes) else {
            return Self::default();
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
                        wiki: matches!(link_type, LinkType::WikiLink { .. }),
                        line: line(),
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
        note
    }
}

fn add_heading(index: &mut BTreeMap<String, Result<usize, Problem>>, key: String, line: usize) {
    index
        .entry(key)
        .and_modify(|entry| *entry = Err(Problem::AmbiguousHeading))
        .or_insert(Ok(line));
}

struct Destination {
    path: String,
    fragment: Option<String>,
    wiki: bool,
    bare_wiki: bool,
}

impl Destination {
    fn resolve(
        self,
        notes: &BTreeMap<String, ParsedNote>,
        paths_by_stem: &BTreeMap<&str, Vec<&str>>,
        stems: &BTreeMap<&str, Vec<&str>>,
    ) -> Result<Target, Problem> {
        let path = if notes.contains_key(&self.path) {
            self.path.as_str()
        } else if self.wiki && !is_markdown(&self.path) {
            let candidates = paths_by_stem.get(self.path.as_str()).or_else(|| {
                self.bare_wiki
                    .then(|| stems.get(file_name(&self.path)))
                    .flatten()
            });
            match candidates.map(Vec::as_slice) {
                Some([path]) => path,
                Some(_) => return Err(Problem::AmbiguousNote),
                None => return Err(Problem::MissingNote),
            }
        } else if self.bare_wiki {
            let (stem, _) = file_name(&self.path)
                .rsplit_once('.')
                .expect("Markdown extension");
            let mut candidates = stems
                .get(stem)
                .into_iter()
                .flatten()
                .filter(|path| file_name(path) == file_name(&self.path));
            let path = candidates.next().ok_or(Problem::MissingNote)?;
            if candidates.next().is_some() {
                return Err(Problem::AmbiguousNote);
            }
            path
        } else {
            return Err(Problem::MissingNote);
        };
        let heading_line = self
            .fragment
            .as_deref()
            .map(|fragment| {
                let note = &notes[path];
                note.heading_ids
                    .get(fragment)
                    .or_else(|| self.wiki.then(|| note.heading_text.get(fragment)).flatten())
                    .copied()
                    .unwrap_or(Err(Problem::MissingHeading))
            })
            .transpose()?;
        Ok(Target {
            path: path.into(),
            heading_line,
        })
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

fn destination(source: &str, reference: &Reference) -> Result<Option<Destination>, Problem> {
    let (path, fragment) = reference
        .text
        .split_once('#')
        .map_or((reference.text.as_str(), None), |(path, fragment)| {
            (path, Some(fragment))
        });
    let path = if reference.wiki {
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
    let bare_wiki = reference.wiki && !path.is_empty() && !path.contains('/');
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
    if !reference.wiki && !is_markdown(&normalized) {
        return Ok(None);
    }
    let fragment = fragment
        .filter(|fragment| !fragment.is_empty())
        .map(percent_decode)
        .transpose()?;
    Ok(Some(Destination {
        path: normalized,
        fragment,
        wiki: reference.wiki,
        bare_wiki,
    }))
}

fn percent_decode(text: &str) -> Result<String, Problem> {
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
