//! Conservative root-level renames. No operation replaces an existing path.
//! After staging starts, interrupted transactions leave recoverable originals.
use super::{open_component, read_document, Workspace};
use crate::links::rewrite;
use cap_std::fs::{
    Dir, DirBuilder, DirBuilderExt, MetadataExt, OpenOptions, OpenOptionsExt, PermissionsExt,
};
use rustix::fs::{renameat_with, RenameFlags};
use std::{
    collections::BTreeMap,
    io::{self, Write},
    path::Path,
};

const LIMIT: usize = 4 * 1024 * 1024;
type Notes = BTreeMap<String, Vec<u8>>;

fn simple(name: &str) -> bool {
    name.len() <= 128
        && name
            .strip_suffix(".md")
            .is_some_and(super::templates::valid_name)
}

fn changed() -> io::Error {
    io::Error::other("workspace changed or unsafe file attributes")
}

#[derive(PartialEq, Eq, Debug)]
struct Identity {
    device: u64,
    inode: u64,
    owner: u32,
    group: u32,
    mode: u32,
}

fn identity(dir: &Dir, name: &str) -> io::Result<Identity> {
    let meta = dir.symlink_metadata(name)?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.mode() & 0o7133 != 0
        || meta.mode() & 0o600 != 0o600
    {
        return Err(changed());
    }
    Ok(Identity {
        device: meta.dev(),
        inode: meta.ino(),
        owner: meta.uid(),
        group: meta.gid(),
        mode: meta.mode() & 0o777,
    })
}

#[derive(PartialEq, Eq)]
struct Snapshot {
    notes: Notes,
    files: BTreeMap<String, Identity>,
}

impl Workspace {
    fn snapshot(&self, root: &Dir) -> io::Result<Snapshot> {
        let found = self.discover_from(root, &[], true)?;
        if !found.unrepresentable_parents.is_empty() || found.paths.len() > 64 {
            return Err(io::Error::other("rename supports up to 64 indexed notes"));
        }
        let mut notes = Notes::new();
        let mut files = BTreeMap::new();
        let mut total = 0;
        for path in found.paths {
            let name = path
                .to_str()
                .filter(|name| simple(name))
                .ok_or_else(|| io::Error::other("rename requires simple root-level note names"))?;
            if !self.portable_path(name) {
                return Err(io::Error::other("excluded or reserved note path"));
            }
            let id = identity(root, name)?;
            let bytes = read_document(root, &path, (LIMIT - total) as u64)?;
            total += bytes.len();
            if total > LIMIT || bytes.contains(&0) || crate::metadata::parse(&bytes).is_err() {
                return Err(io::Error::other(
                    "rename requires valid, plain notes totaling at most 4 MiB",
                ));
            }
            if id != identity(root, name)? {
                return Err(changed());
            }
            if notes.keys().any(|other| other.eq_ignore_ascii_case(name)) {
                return Err(io::Error::other("case-conflicting note names"));
            }
            notes.insert(name.to_owned(), bytes);
            files.insert(name.to_owned(), id);
        }
        Ok(Snapshot { notes, files })
    }

    /// Ask for review of a bounded, fully checked rename. Returning false makes
    /// no filesystem changes. Success retains original files for recovery.
    pub fn rename_reviewed(
        &self,
        from: &str,
        to: &str,
        review: impl FnOnce(&[String]) -> io::Result<bool>,
    ) -> io::Result<Option<String>> {
        if !simple(from) || !simple(to) || from.eq_ignore_ascii_case(to) {
            return Err(io::Error::other(
                "choose distinct simple root-level .md names",
            ));
        }
        self.check_rename_destination(to)?;
        let root = self.open()?;
        let snapshot = self.snapshot(&root)?;
        if !snapshot.notes.contains_key(from)
            || snapshot
                .notes
                .keys()
                .any(|name| name.eq_ignore_ascii_case(to))
        {
            return Err(io::Error::other("source missing or destination conflicts"));
        }
        let mut preview = Vec::new();
        let edits = rewrite::rewrite(&snapshot.notes, from, to, &mut preview)?;
        let mut expected = snapshot.notes.clone();
        for (name, content) in &edits {
            expected.insert(name.clone(), content.clone());
        }
        if expected.values().map(Vec::len).sum::<usize>() > LIMIT {
            return Err(io::Error::other("rename would exceed 4 MiB"));
        }
        let moved = expected.remove(from).ok_or_else(changed)?;
        expected.insert(to.to_owned(), moved);
        if !review(&preview)? {
            return Ok(None);
        }
        self.check_rename_destination(to)?;
        if self.snapshot(&root)? != snapshot {
            return Err(changed());
        }
        let backup = format!(
            ".igneous-recovery-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos()
        );
        root.create_dir_with(&backup, DirBuilder::new().mode(0o700))?;
        let transaction = Transaction {
            workspace: self,
            root: &root,
            backup: &backup,
            dir: open_component(&root, backup.as_ref())?,
            snapshot: &snapshot,
            edits: &edits,
            from,
            to,
        };
        let result = (|| {
            transaction.stage()?;
            transaction.publish()?;
            if self.snapshot(&self.open()?)?.notes != expected {
                return Err(changed());
            }
            transaction.check_originals()
        })();
        result.map_err(|err| io::Error::other(format!("rename interrupted: {err}. Inspect {backup}/RECOVERY.txt and .bak files before retrying")))?;
        Ok(Some(backup))
    }
}

struct Transaction<'a> {
    workspace: &'a Workspace,
    root: &'a Dir,
    backup: &'a str,
    dir: Dir,
    snapshot: &'a Snapshot,
    edits: &'a Notes,
    from: &'a str,
    to: &'a str,
}

impl Transaction<'_> {
    // All path operands are single components validated by simple() or generated here.
    fn check_directory(&self) -> io::Result<()> {
        let current = self.root.symlink_metadata(self.backup)?;
        let opened = self.dir.dir_metadata()?;
        let root = self.root.dir_metadata()?;
        let visible = self.workspace.open()?.dir_metadata()?;
        if (visible.dev(), visible.ino()) != (root.dev(), root.ino())
            || !current.is_dir()
            || (current.dev(), current.ino()) != (opened.dev(), opened.ino())
            || opened.mode() & 0o777 != 0o700
            || root.uid() != opened.uid()
            || root.mode() & 0o022 != 0
        {
            return Err(changed());
        }
        Ok(())
    }

    fn save(&self, name: &str, bytes: &[u8], mode: u32) -> io::Result<()> {
        let mut file = self.dir.open_with(
            name,
            OpenOptions::new().write(true).create_new(true).mode(0o600),
        )?;
        file.write_all(bytes)?;
        file.set_permissions(cap_std::fs::Permissions::from_mode(mode))?;
        file.sync_all()
    }

    fn stage(&self) -> io::Result<()> {
        self.check_directory()?;
        let mut recovery=format!("Rename {} to {}. Originals are named NAME.bak. NAME.reviewed contains a separate copy of the bytes at review time. Keep both if they differ. A missing backup may mean staging stopped early. Never overwrite an existing file. Compare each path with its backup, preserve any concurrent versions separately and restore missing originals from .bak files. Check links before removing any copies. Files ending .next are proposed replacements.\n",self.from,self.to);
        for name in self.edits.keys() {
            let id = &self.snapshot.files[name];
            let meta = self.dir.dir_metadata()?;
            if id.owner != meta.uid() || id.group != meta.gid() {
                return Err(changed());
            }
            recovery.push_str(&format!("{name}.bak -> {name}\n"));
        }
        self.save("RECOVERY.txt", recovery.as_bytes(), 0o600)?;
        for (name, bytes) in self.edits {
            // A writer that opened the old inode before the move may still
            // modify its .bak entry. Retain an independent recovery copy.
            self.save(
                &format!("{name}.reviewed"),
                &self.snapshot.notes[name],
                0o600,
            )?;
            self.save(
                &format!("{name}.next"),
                bytes,
                self.snapshot.files[name].mode,
            )?;
        }
        for name in self.edits.keys() {
            self.check_directory()?;
            if identity(self.root, name)? != self.snapshot.files[name]
                || read_document(self.root, Path::new(name), LIMIT as u64)?
                    != self.snapshot.notes[name]
            {
                return Err(changed());
            }
            renameat_with(
                self.root,
                name.as_str(),
                &self.dir,
                format!("{name}.bak"),
                RenameFlags::NOREPLACE,
            )?;
        }
        self.check_originals()
    }

    fn check_originals(&self) -> io::Result<()> {
        self.check_directory()?;
        for name in self.edits.keys() {
            let saved = format!("{name}.bak");
            let reviewed = format!("{name}.reviewed");
            if read_document(&self.dir, Path::new(&reviewed), LIMIT as u64)?
                != self.snapshot.notes[name]
                || identity(&self.dir, &saved)? != self.snapshot.files[name]
                || read_document(&self.dir, Path::new(&saved), LIMIT as u64)?
                    != self.snapshot.notes[name]
            {
                return Err(changed());
            }
        }
        Ok(())
    }

    fn publish(&self) -> io::Result<()> {
        self.check_originals()?;
        for (name, bytes) in self.edits {
            self.check_directory()?;
            let staged = format!("{name}.next");
            let id = identity(&self.dir, &staged)?;
            if id.owner != self.snapshot.files[name].owner
                || id.group != self.snapshot.files[name].group
                || id.mode != self.snapshot.files[name].mode
                || read_document(&self.dir, Path::new(&staged), LIMIT as u64)? != *bytes
            {
                return Err(changed());
            }
            let dest = if name == self.from {
                self.to
            } else {
                name.as_str()
            };
            renameat_with(&self.dir, staged, self.root, dest, RenameFlags::NOREPLACE)?;
            if identity(self.root, dest)? != id {
                return Err(changed());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        os::unix::fs::PermissionsExt as _,
        sync::atomic::{AtomicU64, Ordering},
    };

    #[test]
    fn rename_interruptions_never_clobber_competing_paths_or_drop_backups() {
        static ID: AtomicU64 = AtomicU64::new(0);
        for fault in ["backup", "original", "publish", "tamper", "alias"] {
            let path = std::env::temp_dir().join(format!(
                "igneous-rename-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
            for (name, bytes) in [("a.md", "[go](b.md)"), ("b.md", "# Title")] {
                fs::write(path.join(name), bytes).unwrap();
                fs::set_permissions(path.join(name), fs::Permissions::from_mode(0o600)).unwrap();
            }
            let workspace = Workspace::resolve(&path, Some(&path), None).unwrap();
            let root = workspace.open().unwrap();
            let snapshot = workspace.snapshot(&root).unwrap();
            let edits = rewrite::rewrite(&snapshot.notes, "b.md", "c.md", &mut Vec::new()).unwrap();
            root.create_dir_with("backup", DirBuilder::new().mode(0o700))
                .unwrap();
            let tx = Transaction {
                workspace: &workspace,
                root: &root,
                backup: "backup",
                dir: root.open_dir("backup").unwrap(),
                snapshot: &snapshot,
                edits: &edits,
                from: "b.md",
                to: "c.md",
            };
            let saved = path.join("backup/b.md.bak");
            if fault == "backup" {
                fs::write(&saved, "collision").unwrap();
                assert!(tx.stage().is_err());
                assert_eq!(fs::read_to_string(&saved).unwrap(), "collision");
                assert_eq!(fs::read_to_string(path.join("b.md")).unwrap(), "# Title");
            } else {
                tx.stage().unwrap();
                assert!(!path.join("a.md").exists());
                assert!(path.join("backup/RECOVERY.txt").exists());
                match fault {
                    "original" => fs::write(&saved, "late write").unwrap(),
                    "publish" => fs::write(path.join("c.md"), "collision").unwrap(),
                    "tamper" => fs::write(path.join("backup/a.md.next"), "tamper").unwrap(),
                    "alias" => {
                        fs::rename(path.join("backup"), path.join("retained")).unwrap();
                        std::os::unix::fs::symlink("retained", path.join("backup")).unwrap();
                    }
                    _ => unreachable!(),
                }
                assert!(tx.publish().is_err());
                assert_eq!(
                    fs::read_to_string(path.join("backup/b.md.reviewed")).unwrap(),
                    "# Title"
                );
                assert_eq!(
                    fs::read_to_string(saved).unwrap(),
                    if fault == "original" {
                        "late write"
                    } else {
                        "# Title"
                    }
                );
                if fault == "publish" {
                    assert_eq!(fs::read_to_string(path.join("c.md")).unwrap(), "collision");
                    assert_eq!(fs::read_to_string(path.join("a.md")).unwrap(), "[go](c.md)");
                } else {
                    assert!(!path.join("a.md").exists());
                }
            }
            assert_eq!(
                fs::read_to_string(path.join("backup/a.md.bak")).unwrap(),
                "[go](b.md)"
            );
            fs::remove_dir_all(path).unwrap();
        }
    }
}
