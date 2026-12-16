//! Read-only in-memory workspace snapshots.

use std::path::{Path, PathBuf};
use std::{collections::BTreeMap, io};

use crate::labels::{self, Filter};
use crate::links::{Links, ParsedNote};
use crate::metadata::{self, Metadata, Value};
use crate::workspace::{read_document, Workspace};

pub(crate) const MAX_DOCUMENT_BYTES: u64 = 8 * 1024 * 1024;

/// A note's portable identifier and its available decoded metadata.
#[derive(Debug, PartialEq)]
pub struct Document {
    pub path: String,
    pub title: String,
    pub tags: Vec<String>,
    pub metadata: Option<Metadata>,
}

impl Document {
    /// Return the bytewise-lowest exact label, or `None` if there are no tags.
    pub fn primary_label(&self) -> Option<&str> {
        self.tags.iter().map(String::as_str).min()
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub path: String,
    pub code: &'static str,
    pub message: String,
    pub warning: bool,
    pub position: Option<(usize, usize)>,
}

#[derive(Debug, Default, PartialEq)]
pub struct Index {
    documents: Vec<Document>,
    diagnostics: Vec<Diagnostic>,
    links: Links,
}

impl Index {
    /// Build a fresh snapshot without touching source files or retaining their bodies.
    pub fn build(workspace: &Workspace, exclusions: &[PathBuf]) -> io::Result<Self> {
        let root = workspace.open()?;
        let discovered = workspace.discover_from(&root, exclusions, true)?;
        let mut index = Self::default();
        let mut notes = BTreeMap::new();
        for parent in discovered.unrepresentable_parents {
            let parent = if parent.as_os_str().is_empty() {
                ".".into()
            } else {
                portable_path(&parent)
            };
            index.record(
                &parent,
                "unrepresentable_path",
                "skipped entries whose paths cannot be represented as Unicode",
                true,
                None,
            );
        }
        for relative in discovered.paths {
            let path = portable_path(&relative);
            let mut document = Document {
                path,
                title: relative
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .unwrap_or_default()
                    .into(),
                tags: Vec::new(),
                metadata: None,
            };
            let mut parsed = ParsedNote::default();
            match read_document(&root, &relative, MAX_DOCUMENT_BYTES) {
                Ok(bytes) if bytes.len() as u64 <= MAX_DOCUMENT_BYTES => {
                    index.decode(&mut document, &bytes);
                    parsed = ParsedNote::parse(&bytes);
                }
                Ok(_) => index.record(
                    &document.path,
                    "document_limit",
                    "note exceeds 8 MiB",
                    false,
                    None,
                ),
                Err(error) => index.record(
                    &document.path,
                    "read_failed",
                    &error.to_string(),
                    false,
                    None,
                ),
            }
            notes.insert(document.path.clone(), parsed);
            index.documents.push(document);
        }
        index.links = Links::build(&notes);
        index.documents.sort_by(|a, b| a.path.cmp(&b.path));
        index.diagnostics.sort_by(|a, b| {
            (
                &a.path,
                a.position.unwrap_or((usize::MAX, usize::MAX)),
                a.code,
            )
                .cmp(&(
                    &b.path,
                    b.position.unwrap_or((usize::MAX, usize::MAX)),
                    b.code,
                ))
        });
        Ok(index)
    }

    fn decode(&mut self, document: &mut Document, bytes: &[u8]) {
        let path = &document.path;
        let metadata = match metadata::parse(bytes) {
            Ok(metadata) => metadata,
            Err(error) => {
                self.record(
                    path,
                    error.code,
                    &error.message,
                    false,
                    Some((error.line, error.column)),
                );
                return;
            }
        };

        match metadata.get("title") {
            Some(Value::String(title)) if !title.trim().is_empty() => {
                document.title.clone_from(title)
            }
            Some(_) => self.record(
                path,
                "invalid_title",
                "title must be a nonempty string",
                false,
                None,
            ),
            None => {}
        }
        match labels::extract(&metadata) {
            Ok(labels) => {
                document.tags = labels.tags.into_iter().map(str::to_owned).collect();
                for tag in labels.duplicates {
                    self.record(
                        path,
                        "duplicate_tag",
                        &format!("duplicate label: {tag}"),
                        true,
                        None,
                    );
                }
            }
            Err(_) => self.record(
                path,
                "invalid_tags",
                "tags must be a list of nonempty strings without surrounding whitespace",
                false,
                None,
            ),
        }
        document.metadata = Some(metadata);
    }

    fn record(
        &mut self,
        path: &str,
        code: &'static str,
        message: &str,
        warning: bool,
        position: Option<(usize, usize)>,
    ) {
        self.diagnostics.push(Diagnostic {
            path: path.into(),
            code,
            message: message.into(),
            warning,
            position,
        });
    }

    /// Filter documents in ascending bytewise UTF-8 path order.
    pub fn documents<'a>(&'a self, filter: Filter<'a>) -> impl Iterator<Item = &'a Document> {
        self.documents
            .iter()
            .filter(move |doc| filter.matches(&doc.tags))
    }

    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    pub fn links(&self) -> &Links {
        &self.links
    }
}

pub(crate) fn portable_path(path: &Path) -> String {
    path.iter()
        .map(|part| part.to_str().expect("discovery checked Unicode"))
        .collect::<Vec<_>>()
        .join("/")
}
