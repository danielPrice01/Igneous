use igneous_core::{index::Index, labels::Filter, watch::Watcher, workspace::Workspace};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "igneous watch {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn automatic_reconciliation_converges_after_external_edits_and_atomic_saves() {
    let root = Fixture::new();
    let workspace = Workspace::resolve(&root.0, None, None).unwrap();
    let watcher = Watcher::start(workspace, Vec::new(), Duration::from_millis(15)).unwrap();
    let initial = watcher.snapshot();
    let note = root.0.join("created.md");
    fs::write(&note, "---\ntitle: Created\n---\n").unwrap();
    wait_for(&watcher, &[("created.md", "Created")]);

    fs::write(&note, "---\ntitle: Edited\n---\n").unwrap();
    wait_for(&watcher, &[("created.md", "Edited")]);

    let temporary = root.0.join("temporary");
    let replacement = "---\ntitle: Replaced\n---\n";
    fs::write(&temporary, replacement).unwrap();
    fs::rename(temporary, &note).unwrap();
    wait_for(&watcher, &[("created.md", "Replaced")]);

    let moved = root.0.join("renamed.md");
    fs::rename(&note, &moved).unwrap();
    fs::write(&note, "# A different note").unwrap();
    fs::remove_file(&note).unwrap();
    wait_for(&watcher, &[("renamed.md", "Replaced")]);
    assert_eq!(fs::read_to_string(&moved).unwrap(), replacement);
    assert!(initial.documents(Filter::default()).next().is_none());

    fs::remove_file(moved).unwrap();
    wait_for(&watcher, &[]);
}

#[test]
fn explicit_refresh_keeps_last_good_snapshot_if_the_root_is_inaccessible() {
    let fixture = Fixture::new();
    let root = fixture.0.join("notes");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("before.md"), "# Before").unwrap();
    let workspace = Workspace::resolve(&root, None, None).unwrap();
    let watcher = Watcher::start(workspace, Vec::new(), Duration::from_secs(60)).unwrap();
    let moved = fixture.0.join("moved");
    fs::rename(&root, &moved).unwrap();
    assert!(watcher.refresh().is_err());
    assert!(watcher.last_error().is_some());
    assert_eq!(
        watcher
            .snapshot()
            .documents(Filter::default())
            .next()
            .unwrap()
            .path,
        "before.md"
    );
    fs::rename(moved, &root).unwrap();
    fs::write(root.join("second.md"), "# Second").unwrap();
    watcher.refresh().unwrap();
    assert!(watcher.last_error().is_none());
    let clean = Index::build(&Workspace::resolve(&root, None, None).unwrap(), &[]).unwrap();
    assert_eq!(*watcher.snapshot(), clean);
}

fn wait_for(watcher: &Watcher, expected: &[(&str, &str)]) {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let snapshot = watcher.snapshot();
        let rows: Vec<_> = snapshot
            .documents(Filter::default())
            .map(|doc| (doc.path.as_str(), doc.title.as_str()))
            .collect();
        if rows == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "expected {expected:?}, got {rows:?}"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}
