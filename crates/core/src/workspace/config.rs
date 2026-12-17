//! Read the configuration file explicitly selected through IGNEOUS_CONFIG.

use super::{canonical_directory, is_relative_path, open_root, read_document, templates};
use crate::metadata::{self, Value};
use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
};

const MAX_BYTES: u64 = 64 * 1024;

#[derive(Default)]
pub(super) struct Config {
    pub(super) root: Option<PathBuf>,
    pub(super) exclusions: Vec<PathBuf>,
    pub(super) templates: BTreeMap<String, String>,
}

impl Config {
    pub(super) fn load() -> io::Result<Self> {
        let Some(path) = std::env::var_os("IGNEOUS_CONFIG").filter(|value| !value.is_empty())
        else {
            return Ok(Self::default());
        };
        let path = PathBuf::from(path);
        Self::read(&path).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("configuration {}: {error}", path.display()),
            )
        })
    }

    fn read(path: &Path) -> io::Result<Self> {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return Err(invalid("IGNEOUS_CONFIG must be an absolute file path"));
        };
        if !path.is_absolute() {
            return Err(invalid("IGNEOUS_CONFIG must be an absolute file path"));
        }
        let directory = open_root(&canonical_directory(parent)?)?;
        let bytes = read_document(&directory, Path::new(name), MAX_BYTES)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(invalid("configuration exceeds 64 KiB"));
        }
        let text =
            std::str::from_utf8(&bytes).map_err(|_| invalid("configuration must be UTF-8"))?;
        let (mut fields, _) = metadata::parse_header(text).map_err(|error| {
            invalid(format!(
                "line {}, column {}: {}",
                error.line, error.column, error.message
            ))
        })?;

        let root = match fields.get("workspace") {
            None => None,
            Some(Value::String(path)) if !path.trim().is_empty() && !path.contains('\0') => {
                Some(PathBuf::from(path))
            }
            Some(_) => return Err(invalid("workspace must be a nonempty path string")),
        };
        let exclusions = match fields.get("exclude") {
            None => Vec::new(),
            Some(Value::Sequence(values)) => values
                .iter()
                .map(|value| match value {
                    Value::String(path)
                        if !path.contains('\0') && is_relative_path(Path::new(path)) =>
                    {
                        Ok(PathBuf::from(path))
                    }
                    _ => Err(invalid(
                        "exclude entries must be literal workspace-relative paths",
                    )),
                })
                .collect::<io::Result<_>>()?,
            Some(_) => {
                return Err(invalid(
                    "exclude must be a list of workspace-relative paths",
                ))
            }
        };
        let templates = match fields.remove("templates") {
            None => BTreeMap::new(),
            Some(Value::Mapping(values)) => values
                .into_iter()
                .map(|(name, value)| match value {
                    Value::String(text) if templates::valid_name(&name) && !text.contains('\0') => {
                        Ok((name, text))
                    }
                    _ => Err(invalid(format!(
                        "invalid template {name:?}: expected an ASCII identifier and a string without NUL bytes"
                    ))),
                })
                .collect::<io::Result<_>>()?,
            Some(_) => return Err(invalid("templates must be a mapping of names to strings")),
        };
        Ok(Self {
            root,
            exclusions,
            templates,
        })
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
