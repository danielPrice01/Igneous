use igneous_core::workspace::{Workspace, VAULT_MARKER};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        loop {
            let path = std::env::temp_dir().join(format!(
                "igneous workspace {}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Self(path),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
                Err(error) => panic!("create workspace fixture: {error}"),
            }
        }
    }

    fn dir(&self, path: &str) -> PathBuf {
        let path = self.0.join(path);
        fs::create_dir_all(&path).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn preview_is_bounded_and_stays_in_the_workspace() {
    let fixture = Fixture::new();
    let root = fixture.dir("notes");
    let note = Path::new("paper.md");
    fs::write(root.join(note), b"# Note\nContents").unwrap();
    fs::write(fixture.0.join("outside.md"), b"outside").unwrap();
    let workspace = Workspace::resolve(&root, Some(&root), None).unwrap();
    assert_eq!(
        workspace.read_note_prefix(note, 6).unwrap(),
        (b"# Note".to_vec(), true)
    );
    assert_eq!(
        workspace.read_note_prefix(note, 15).unwrap(),
        (b"# Note\nContents".to_vec(), false)
    );
    assert!(workspace
        .read_note_prefix(Path::new("../outside.md"), 8)
        .is_err());
    assert!(workspace.read_note_prefix(&root.join(note), 8).is_err());

    #[cfg(unix)]
    {
        fs::remove_file(root.join(note)).unwrap();
        std::os::unix::fs::symlink(fixture.0.join("outside.md"), root.join(note)).unwrap();
        assert!(workspace.read_note_prefix(note, 8).is_err());
    }
}

#[test]
fn root_precedence_and_nearest_vault() {
    let fixture = Fixture::new();
    let vault = fixture.dir("outer");
    let nested = fixture.dir("outer/inner");
    let start = fixture.dir("outer/inner/start");
    let configured = fixture.dir("configured");
    let explicit = fixture.dir("explicit");
    fs::create_dir(vault.join(VAULT_MARKER)).unwrap();
    fs::create_dir(nested.join(VAULT_MARKER)).unwrap();

    assert_eq!(
        Workspace::resolve(&start, None, None).unwrap().root(),
        nested.canonicalize().unwrap()
    );
    assert_eq!(
        Workspace::resolve(&start, None, Some(&configured))
            .unwrap()
            .root(),
        configured.canonicalize().unwrap()
    );
    assert_eq!(
        Workspace::resolve(
            &start,
            Some(Path::new("../../../explicit")),
            Some(&configured)
        )
        .unwrap()
        .root(),
        explicit.canonicalize().unwrap()
    );
}

#[test]
fn ordinary_directory_is_read_only_until_explicit_initialization() {
    let fixture = Fixture::new();
    let root = fixture.dir("notes");
    let workspace = Workspace::resolve(&root, None, None).unwrap();
    assert_eq!(workspace.root(), root.canonicalize().unwrap());
    assert!(workspace.discover(&[]).unwrap().is_empty());
    assert!(!root.join(VAULT_MARKER).exists());
    assert!(workspace.initialize().unwrap());
    assert!(root.join(VAULT_MARKER).is_dir());
    assert!(!workspace.initialize().unwrap());
    assert!(fs::read_dir(root.join(VAULT_MARKER))
        .unwrap()
        .next()
        .is_none());
}

#[test]
fn rejects_marker_conflicts_and_invalid_roots() {
    let fixture = Fixture::new();
    let root = fixture.dir("conflict");
    let workspace = Workspace::resolve(&root, None, None).unwrap();
    let conflict = root.join(VAULT_MARKER);
    fs::write(&conflict, b"do not overwrite").unwrap();
    assert_eq!(
        workspace.initialize().unwrap_err().kind(),
        ErrorKind::AlreadyExists
    );
    assert_eq!(fs::read(&conflict).unwrap(), b"do not overwrite");
    assert!(Workspace::resolve(&root, None, None).is_err());
    assert!(Workspace::resolve(&root, Some(&conflict), None).is_err());
    assert!(Workspace::resolve(&root, Some(Path::new("missing")), None).is_err());
}

#[test]
fn discovers_sorted_relative_markdown_paths_with_literal_exclusions() {
    let fixture = Fixture::new();
    let root = fixture.dir("notes");
    for directory in ["deep space", "exclude", ".git", VAULT_MARKER] {
        fs::create_dir(root.join(directory)).unwrap();
    }
    for name in [
        "Z.md",
        "deep space/風.MD",
        "deep space/hidden.md",
        "exclude/a.md",
        ".git/a.md",
        ".igneous/a.md",
        "other.txt",
    ] {
        fs::write(root.join(name), b"unchanged").unwrap();
    }
    let workspace = Workspace::resolve(&root, None, None).unwrap();
    assert_eq!(
        workspace
            .discover(&["exclude".into(), "deep space/hidden.md".into()])
            .unwrap(),
        vec![
            PathBuf::from("Z.md"),
            PathBuf::from("deep space").join("風.MD")
        ]
    );
    assert_eq!(fs::read(root.join("Z.md")).unwrap(), b"unchanged");
    assert_eq!(
        workspace
            .discover(&["../outside".into()])
            .unwrap_err()
            .kind(),
        ErrorKind::InvalidInput
    );
}

#[cfg(unix)]
#[test]
fn discovers_beneath_a_search_only_ancestor() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = Fixture::new();
    let ancestor = fixture.dir("restricted");
    let root = fixture.dir("restricted/notes");
    fs::write(root.join("note.md"), b"note").unwrap();
    fs::set_permissions(&ancestor, fs::Permissions::from_mode(0o111)).unwrap();
    let result =
        Workspace::resolve(&root, None, None).and_then(|workspace| workspace.discover(&[]));
    fs::set_permissions(&ancestor, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(result.unwrap(), [PathBuf::from("note.md")]);
}

#[cfg(unix)]
#[test]
fn skips_symlink_loops_and_escapes() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let root = fixture.dir("notes");
    let outside = fixture.dir("outside");
    fs::write(outside.join("external.md"), b"outside").unwrap();
    symlink(&outside, root.join("external-dir")).unwrap();
    symlink(outside.join("external.md"), root.join("external.md")).unwrap();
    symlink(&root, root.join("loop")).unwrap();
    let workspace = Workspace::resolve(&root, None, None).unwrap();
    assert!(workspace.discover(&[]).unwrap().is_empty());
    symlink(&outside, root.join(VAULT_MARKER)).unwrap();
    assert!(workspace.initialize().is_err());
    assert!(Workspace::resolve(&root, None, None).is_err());
}

#[cfg(unix)]
#[test]
fn initialization_rejects_root_replaced_by_a_symlink() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new();
    let root = fixture.dir("notes");
    let target = fixture.dir("outside");
    let workspace = Workspace::resolve(&root, None, None).unwrap();
    fs::rename(&root, fixture.0.join("old notes")).unwrap();
    symlink(&target, root).unwrap();
    assert!(workspace.initialize().is_err());
    assert!(!target.join(VAULT_MARKER).exists());
    assert!(workspace.discover(&[]).is_err());
}

#[test]
fn concurrent_initialization_creates_one_marker() {
    use std::sync::{Arc, Barrier};

    let fixture = Fixture::new();
    let root = fixture.dir("notes");
    let start = Arc::new(Barrier::new(7));
    let mut workers = Vec::new();
    for _ in 0..6 {
        let root = root.clone();
        let start = Arc::clone(&start);
        workers.push(std::thread::spawn(move || {
            start.wait();
            Workspace::resolve(&root, None, None)
                .unwrap()
                .initialize()
                .unwrap()
        }));
    }
    start.wait();
    let created: Vec<_> = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .collect();
    assert_eq!(created.iter().filter(|result| **result).count(), 1);
    assert!(root.join(VAULT_MARKER).is_dir());
}

#[test]
fn discovery_skips_reserved_case_variants_in_read_only_tree() {
    let fixture = Fixture::new();
    let root = fixture.dir("notes");
    let reserved = fixture.dir("notes/.IGNEOUS");
    fs::write(reserved.join("internal.md"), b"internal").unwrap();
    fs::write(root.join("note.md"), b"note").unwrap();
    let original = root.metadata().unwrap().permissions();
    let mut readonly = original.clone();
    readonly.set_readonly(true);
    fs::set_permissions(&root, readonly).unwrap();
    let result =
        Workspace::resolve(&root, None, None).and_then(|workspace| workspace.discover(&[]));
    fs::set_permissions(&root, original).unwrap();
    assert_eq!(result.unwrap(), [PathBuf::from("note.md")]);
}

#[cfg(windows)]
#[test]
fn windows_rejects_ambiguous_overrides() {
    let fixture = Fixture::new();
    for override_path in [r"C:notes", r"\notes"] {
        let error =
            Workspace::resolve(&fixture.0, Some(Path::new(override_path)), None).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::InvalidInput);
        assert!(error.to_string().contains("ambiguous root"));
    }
}

#[cfg(windows)]
#[test]
fn windows_discovery_does_not_follow_junctions() {
    let fixture = Fixture::new();
    let root = fixture.dir("notes");
    let outside = fixture.dir("outside");
    fs::write(outside.join("external.md"), b"outside").unwrap();
    let junction = root.join("outside junction");
    make_junction(&junction, &outside);
    let discovered = Workspace::resolve(&root, None, None).unwrap().discover(&[]);
    fs::remove_dir(junction).unwrap();
    assert!(discovered.unwrap().is_empty());
    assert_eq!(fs::read(outside.join("external.md")).unwrap(), b"outside");
}

#[cfg(windows)]
#[test]
fn windows_rejects_junctions_at_marker_and_replaced_root() {
    let fixture = Fixture::new();
    let root = fixture.dir("notes");
    let outside = fixture.dir("outside");
    let workspace = Workspace::resolve(&root, None, None).unwrap();
    let marker = root.join(VAULT_MARKER);
    make_junction(&marker, &outside);
    let marker_init = workspace.initialize();
    let marker_resolve = Workspace::resolve(&root, None, None);
    fs::remove_dir(marker).unwrap();

    fs::rename(&root, fixture.0.join("old notes")).unwrap();
    make_junction(&root, &outside);
    let replaced_init = workspace.initialize();
    let replaced_discovery = workspace.discover(&[]);
    fs::remove_dir(root).unwrap();

    assert_eq!(marker_init.unwrap_err().kind(), ErrorKind::AlreadyExists);
    assert!(marker_resolve.is_err());
    assert!(replaced_init.is_err());
    assert!(replaced_discovery.is_err());
    assert!(!outside.join(VAULT_MARKER).exists());
}

#[cfg(windows)]
fn make_junction(junction: &Path, target: &Path) {
    let status = std::process::Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "$ErrorActionPreference = 'Stop'; \
             New-Item -ItemType Junction -Path $env:TEST_JUNCTION -Target $env:TEST_TARGET | Out-Null",
        ])
        .env("TEST_JUNCTION", junction)
        .env("TEST_TARGET", target)
        .status()
        .unwrap();
    assert!(status.success(), "create temporary directory junction");
}
