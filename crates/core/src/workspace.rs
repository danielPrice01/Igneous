//! Read-only workspace discovery and explicit workspace writes.

#[cfg(not(target_os = "macos"))]
use cap_fs_ext::DirExt;
use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt, OpenOptionsSyncExt};
use cap_std::{ambient_authority, fs::Dir};
use std::collections::BTreeMap;
use std::io;
use std::io::{ErrorKind, Read};
use std::path::{Component, Path, PathBuf};

mod config;
#[cfg(any(target_os = "linux", target_os = "macos"))]
mod rename;
mod templates;

/// An empty directory at the vault root is sufficient to mark the vault.
pub const VAULT_MARKER: &str = ".igneous";

pub(crate) struct Discovery {
    pub paths: Vec<PathBuf>,
    pub unrepresentable_parents: Vec<PathBuf>,
}

/// A workspace with a canonical directory root.
#[derive(Debug)]
pub struct Workspace {
    root: PathBuf,
    exclusions: Vec<PathBuf>,
    templates: BTreeMap<String, String>,
}

impl Workspace {
    /// Select a workspace using the optional configuration named by
    /// `IGNEOUS_CONFIG`, then apply its literal discovery exclusions.
    pub fn configured(start: &Path, explicit: Option<&Path>) -> io::Result<Self> {
        let config = config::Config::load()?;
        let mut workspace = Self::resolve(start, explicit, config.root.as_deref())?;
        workspace.exclusions = config.exclusions;
        workspace.templates = config.templates;
        Ok(workspace)
    }

    /// Select the explicit root, configured root, nearest vault, or the start.
    pub fn resolve(
        start: &Path,
        explicit: Option<&Path>,
        configured: Option<&Path>,
    ) -> io::Result<Self> {
        if let Some(root) = explicit.or(configured) {
            if !root.is_absolute()
                && (root.has_root()
                    || matches!(root.components().next(), Some(Component::Prefix(_))))
            {
                return Err(io::Error::new(
                    ErrorKind::InvalidInput,
                    format!(
                        "workspace override has an ambiguous root: {}",
                        root.display()
                    ),
                ));
            }
            return Ok(Self {
                root: canonical_directory(&start.join(root))?,
                exclusions: Vec::new(),
                templates: BTreeMap::new(),
            });
        }

        let start = canonical_directory(start)?;
        for ancestor in start.ancestors() {
            if has_marker(&open_root(ancestor)?, ancestor)? {
                return Ok(Self {
                    root: ancestor.to_owned(),
                    exclusions: Vec::new(),
                    templates: BTreeMap::new(),
                });
            }
        }
        Ok(Self {
            root: start,
            exclusions: Vec::new(),
            templates: BTreeMap::new(),
        })
    }

    /// Return the canonical directory selected during resolution.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Create the vault marker. An existing directory is a successful no-op.
    pub fn initialize(&self) -> io::Result<bool> {
        create_marker(&open_root(&self.root)?, &self.root)
    }

    /// Discover regular Markdown files, sorted as native relative paths.
    ///
    /// Exclusions are literal relative paths. Symlinks are not traversed, and
    /// callers must recheck containment before opening a returned path.
    pub fn discover(&self, exclusions: &[PathBuf]) -> io::Result<Vec<PathBuf>> {
        Ok(self.discover_from(&self.open()?, exclusions, false)?.paths)
    }

    /// Read a bounded prefix of a workspace-relative note without following
    /// symlinks. The flag reports whether more bytes exist.
    pub fn read_note_prefix(&self, relative: &Path, limit: u16) -> io::Result<(Vec<u8>, bool)> {
        let mut bytes = read_document(&self.open()?, relative, limit.into())?;
        let truncated = bytes.len() > usize::from(limit);
        bytes.truncate(usize::from(limit));
        Ok((bytes, truncated))
    }

    pub(crate) fn open(&self) -> io::Result<Dir> {
        open_root(&self.root)
    }

    pub(crate) fn discover_from(
        &self,
        root: &Dir,
        exclusions: &[PathBuf],
        unicode_only: bool,
    ) -> io::Result<Discovery> {
        for path in exclusions {
            if !is_relative_path(path) {
                return Err(io::Error::new(
                    ErrorKind::InvalidInput,
                    format!(
                        "expected a workspace-relative exclusion: {}",
                        path.display()
                    ),
                ));
            }
        }

        let mut pending = vec![PathBuf::new()];
        let mut paths = Vec::new();
        let mut unrepresentable_parents = Vec::new();
        while let Some(directory) = pending.pop() {
            let absolute = self.root.join(&directory);
            // Open every component relative to the verified root. Applying
            // no-follow only to the last component would miss an intermediate swap.
            let opened =
                open_descendant(root, &directory).map_err(|error| at_path(&absolute, error))?;
            for entry in opened
                .entries()
                .map_err(|error| at_path(&absolute, error))?
            {
                let entry = entry.map_err(|error| at_path(&absolute, error))?;
                let name = entry.file_name();
                let relative = directory.join(&name);
                let reserved = name.to_str().is_some_and(|name| {
                    [".git", VAULT_MARKER]
                        .iter()
                        .any(|reserved| name.eq_ignore_ascii_case(reserved))
                });
                if reserved || exclusions.contains(&relative) || self.exclusions.contains(&relative)
                {
                    continue;
                }
                if unicode_only && name.to_str().is_none() {
                    unrepresentable_parents.push(directory.clone());
                    continue;
                }

                let kind = entry
                    .file_type()
                    .map_err(|error| at_path(&self.root.join(&relative), error))?;
                if kind.is_dir() {
                    pending.push(relative);
                } else if kind.is_file()
                    && relative
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
                {
                    paths.push(relative);
                }
            }
        }
        paths.sort();
        unrepresentable_parents.sort();
        unrepresentable_parents.dedup();
        Ok(Discovery {
            paths,
            unrepresentable_parents,
        })
    }
}

pub(crate) fn read_document(root: &Dir, relative: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let invalid = || io::Error::new(ErrorKind::InvalidInput, "expected a relative note path");
    let (Some(parent), Some(name)) = (relative.parent(), relative.file_name()) else {
        return Err(invalid());
    };
    if !is_relative_path(relative) {
        return Err(invalid());
    }
    let parent = open_descendant(root, parent)?;
    let mut options = cap_std::fs::OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No).nonblock(true);
    let file = parent.open_with(name, &options)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "expected a regular Markdown file",
        ));
    }
    #[cfg(windows)]
    if is_reparse_point(&metadata) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "unexpected file reparse point",
        ));
    }
    let mut bytes = Vec::new();
    file.take(limit.saturating_add(1)).read_to_end(&mut bytes)?;
    Ok(bytes)
}

fn is_relative_path(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path.components().all(|part| match part {
            // Opening each component separately must not give it a new root.
            Component::Normal(name) => Path::new(name).components().next() == Some(part),
            _ => false,
        })
}

fn canonical_directory(path: &Path) -> io::Result<PathBuf> {
    let directory = path.canonicalize().map_err(|error| at_path(path, error))?;
    #[cfg(windows)]
    require_drive_path(&directory)?;
    let metadata = directory.metadata().map_err(|error| at_path(path, error))?;
    if !metadata.is_dir() {
        return Err(io::Error::new(
            ErrorKind::InvalidInput,
            format!("expected a directory: {}", path.display()),
        ));
    }
    Ok(directory)
}

#[cfg(windows)]
fn require_drive_path(path: &Path) -> io::Result<()> {
    use std::path::Prefix::{Disk, VerbatimDisk};

    // The capability library reconstructs a DOS path for directory listing
    // and creation. It cannot safely reconstruct an extended UNC path.
    match path.components().next() {
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Disk(_) | VerbatimDisk(_)) => {
            Ok(())
        }
        _ => Err(at_path(
            path,
            io::Error::new(
                ErrorKind::Unsupported,
                "workspace must use a local drive path",
            ),
        )),
    }
}

fn open_root(path: &Path) -> io::Result<Dir> {
    let anchor = path
        .ancestors()
        .last()
        .expect("canonical path has an anchor");
    let root = Dir::open_ambient_dir(anchor, ambient_authority())
        .map_err(|error| at_path(anchor, error))?;
    open_descendant(
        &root,
        path.strip_prefix(anchor).expect("anchor is a prefix"),
    )
    .map_err(|error| at_path(path, error))
}

fn open_descendant(root: &Dir, relative: &Path) -> io::Result<Dir> {
    let mut directory = root.try_clone()?;
    for part in relative.components() {
        directory = open_component(&directory, part.as_os_str())?;
    }
    Ok(directory)
}

#[cfg(target_os = "macos")]
fn open_component(directory: &Dir, name: &std::ffi::OsStr) -> io::Result<Dir> {
    use rustix::fs::{openat, Mode, OFlags};

    // A traversable ancestor need not grant permission to list its entries.
    let search = OFlags::from_bits_retain(libc::O_SEARCH as _);
    let fd = openat(
        directory,
        name,
        search | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?;
    Ok(Dir::from(fd))
}

#[cfg(not(target_os = "macos"))]
fn open_component(directory: &Dir, name: &std::ffi::OsStr) -> io::Result<Dir> {
    let opened = directory.open_dir_nofollow(name)?;
    #[cfg(windows)]
    if is_reparse_point(&opened.dir_metadata()?) {
        return Err(io::Error::new(
            ErrorKind::InvalidData,
            "unexpected directory reparse point",
        ));
    }
    Ok(opened)
}

#[cfg(windows)]
fn is_reparse_point(metadata: &cap_std::fs::Metadata) -> bool {
    use cap_fs_ext::OsMetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
}

fn create_marker(directory: &Dir, path: &Path) -> io::Result<bool> {
    match directory.create_dir(VAULT_MARKER) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == ErrorKind::AlreadyExists && has_marker(directory, path)? => {
            Ok(false)
        }
        Err(error) => Err(at_path(&path.join(VAULT_MARKER), error)),
    }
}

fn has_marker(directory: &Dir, path: &Path) -> io::Result<bool> {
    match directory.symlink_metadata(VAULT_MARKER) {
        Ok(metadata) if metadata.is_dir() => {
            #[cfg(windows)]
            if is_reparse_point(&metadata) {
                return Err(at_path(
                    &path.join(VAULT_MARKER),
                    io::Error::new(ErrorKind::AlreadyExists, "vault marker is a reparse point"),
                ));
            }
            Ok(true)
        }
        Ok(_) => Err(io::Error::new(
            ErrorKind::AlreadyExists,
            format!(
                "vault marker is not a directory: {}",
                path.join(VAULT_MARKER).display()
            ),
        )),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(false),
        Err(error) => Err(at_path(&path.join(VAULT_MARKER), error)),
    }
}

fn at_path(path: &Path, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{}: {error}", path.display()))
}

#[cfg(all(test, windows))]
#[test]
fn windows_rejects_unc_and_device_namespaces() {
    for path in [
        r"\\server\share\notes",
        r"\\?\UNC\server\share\notes",
        r"\\?\Volume{11111111-1111-1111-1111-111111111111}\notes",
    ] {
        assert_eq!(
            require_drive_path(Path::new(path)).unwrap_err().kind(),
            ErrorKind::Unsupported
        );
    }
    assert!(require_drive_path(Path::new(r"\\?\C:\notes")).is_ok());
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    #[test]
    fn an_open_handle_is_not_redirected_by_a_path_replacement() {
        let fixture = std::env::temp_dir().join(format!("igneous-anchor-{}", std::process::id()));
        fs::create_dir(&fixture).unwrap();
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(fixture.clone());
        let root = fixture.join("root");
        let outside = fixture.join("outside");
        let original = fixture.join("original");
        fs::create_dir(&root).unwrap();
        fs::create_dir(&outside).unwrap();
        fs::write(outside.join("note.md"), b"not in the workspace").unwrap();
        let opened = open_root(&root.canonicalize().unwrap()).unwrap();
        fs::rename(&root, &original).unwrap();
        symlink(&outside, &root).unwrap();
        let parent = open_root(&fixture.canonicalize().unwrap()).unwrap();

        assert!(open_descendant(&parent, Path::new("root")).is_err());
        symlink(outside.join("note.md"), original.join("note.md")).unwrap();
        assert!(read_document(&opened, Path::new("note.md"), 1024).is_err());
        assert!(read_document(&opened, Path::new("../outside/note.md"), 1024).is_err());
        assert!(read_document(&opened, Path::new(""), 1024).is_err());

        let nested = original.join("deep");
        fs::create_dir(&nested).unwrap();
        fs::write(nested.join("note.md"), b"in the workspace").unwrap();
        assert_eq!(
            read_document(&opened, Path::new("deep/note.md"), 1024).unwrap(),
            b"in the workspace"
        );
        fs::rename(&nested, original.join("old deep")).unwrap();
        symlink(&outside, nested).unwrap();
        assert!(read_document(&opened, Path::new("deep/note.md"), 1024).is_err());
        assert!(create_marker(&opened, &root).unwrap());
        assert!(!outside.join(VAULT_MARKER).exists());
        assert!(original.join(VAULT_MARKER).is_dir());
    }
}
