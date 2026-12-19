use super::{at_path, open_component, Workspace, VAULT_MARKER};
use cap_fs_ext::{FollowSymlinks, MetadataExt, OpenOptionsFollowExt};
use cap_std::fs::{Dir, Metadata, OpenOptions};
use std::ffi::OsStr;
use std::io::{self, ErrorKind, Write};
use std::path::{Component, Path};
use unicode_normalization::UnicodeNormalization;

pub(super) fn valid_name(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
}

impl Workspace {
    /// Check a literal workspace-relative path against portable component
    /// rules, reserved directories and configured exclusions. Opening the
    /// file still requires separate symlink and identity checks.
    pub fn portable_path(&self, path: &str) -> bool {
        let relative = Path::new(path);
        path.split('/').all(portable_component)
            && !self.exclusions.iter().any(|excluded| {
                let mut parts = relative.components();
                excluded.components().all(|excluded| {
                    parts
                        .next()
                        .is_some_and(|part| names_match(part.as_os_str(), excluded.as_os_str()))
                })
            })
    }

    /// Create a new Markdown note from a named literal template in the shared
    /// configuration. `path` is a slash-separated workspace-relative identifier.
    /// The parent must already exist. Existing entries are never replaced.
    pub fn create_from_template(&self, template: &str, path: &str) -> io::Result<()> {
        let source = self.templates.get(template).ok_or_else(|| {
            io::Error::new(
                ErrorKind::InvalidInput,
                format!("unknown template: {template}"),
            )
        })?;
        let (directory, name) = self.note_destination(path)?;
        write_new(&directory, name, source.as_bytes())
            .map_err(|error| at_path(&self.root.join(path), error))
    }

    pub(crate) fn check_rename_destination(&self, path: &str) -> io::Result<()> {
        let (directory, name) = self.note_destination(path)?;
        match directory.symlink_metadata(name) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error),
            Ok(_) => Err(io::Error::new(
                ErrorKind::AlreadyExists,
                "destination already exists",
            )),
        }
    }

    fn note_destination<'a>(&self, path: &'a str) -> io::Result<(Dir, &'a OsStr)> {
        let relative = Path::new(path);
        if !self.portable_path(path)
            || !relative
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
        {
            return Err(invalid_path());
        }
        let (Some(parent), Some(name)) = (relative.parent(), relative.file_name()) else {
            return Err(invalid_path());
        };
        let mut directory = self.open()?;
        let mut exclusions: Vec<_> = self
            .exclusions
            .iter()
            .map(|path| path.components())
            .collect();
        for component in parent.components() {
            let part = component.as_os_str();
            let child = open_component(&directory, part)?;
            let identity = child.dir_metadata()?;
            for reserved in [".git", VAULT_MARKER] {
                if entry_matches(&directory, OsStr::new(reserved), &identity)? {
                    return Err(invalid_path());
                }
            }
            let mut nested = Vec::new();
            for mut exclusion in exclusions {
                if let Some(excluded) = exclusion.next() {
                    let excluded = excluded.as_os_str();
                    if names_match(excluded, part)
                        || entry_matches(&directory, excluded, &identity)?
                    {
                        if exclusion.as_path().as_os_str().is_empty() {
                            return Err(invalid_path());
                        }
                        nested.push(exclusion);
                    }
                }
            }
            exclusions = nested;
            directory = child;
        }
        for mut exclusion in exclusions {
            if let (Some(excluded), None) = (exclusion.next(), exclusion.next()) {
                if names_match(excluded.as_os_str(), name) {
                    return Err(invalid_path());
                }
            }
        }
        Ok((directory, name))
    }
}

fn invalid_path() -> io::Error {
    io::Error::new(
        ErrorKind::InvalidInput,
        "PATH must be a portable workspace-relative Markdown path outside reserved and excluded paths",
    )
}

// Compare spelling conservatively even when a name does not yet exist. Existing
// directory aliases (e.g. short names or Unicode normalization) are checked by
// identity using the same parent handle as traversal.
fn names_match(left: &OsStr, right: &OsStr) -> bool {
    left == right
        || match (left.to_str(), right.to_str()) {
            (Some(left), Some(right)) => left
                .nfd()
                .flat_map(char::to_uppercase)
                .nfd()
                .eq(right.nfd().flat_map(char::to_uppercase).nfd()),
            _ => false,
        }
}

fn entry_matches(parent: &Dir, name: &OsStr, identity: &Metadata) -> io::Result<bool> {
    match parent.symlink_metadata(name) {
        Ok(entry) => Ok(entry.dev() == identity.dev() && entry.ino() == identity.ino()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn portable_component(name: &str) -> bool {
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name
            .chars()
            .any(|ch| ch.is_control() || "\\:<>\"|?*".contains(ch))
        || [".git", VAULT_MARKER]
            .iter()
            .any(|reserved| name.eq_ignore_ascii_case(reserved))
        || !matches!(
            Path::new(name).components().next(),
            Some(Component::Normal(_))
        )
    {
        return false;
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

fn write_new(parent: &Dir, name: &OsStr, source: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options
        .write(true)
        .create_new(true)
        .follow(FollowSymlinks::No);
    let mut file = parent.open_with(name, &options)?;
    // Write only through the exclusively created handle. If a write fails,
    // unlinking by name could delete a file installed by another process.
    file.write_all(source)
        .and_then(|()| file.sync_all())
        .map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("template write or sync failed; the new file may be incomplete: {error}"),
            )
        })?;
    if !entry_matches(parent, name, &file.metadata()?)? {
        return Err(io::Error::other(
            "new note moved or replaced during creation",
        ));
    }
    Ok(())
}
