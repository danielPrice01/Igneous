//! Automatic reconciliation of read-only workspace snapshots.

use std::io::{self, ErrorKind};
use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::{index::Index, workspace::Workspace};

/// Owns a worker that periodically rebuilds the workspace snapshot.
///
/// Dropping the watcher stops future scans without waiting on filesystem I/O.
/// An in-flight scan can finish, but its results are discarded.
pub struct Watcher {
    state: Arc<Mutex<State>>,
    requests: Sender<Sender<io::Result<()>>>,
}

struct State {
    snapshot: Arc<Index>,
    revision: u64,
    last_error: Option<String>,
}

impl Watcher {
    /// Build the first snapshot synchronously, then poll after each idle interval.
    pub fn start(
        workspace: impl Into<Arc<Workspace>>,
        exclusions: Vec<PathBuf>,
        interval: Duration,
    ) -> io::Result<Self> {
        if interval.is_zero() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "poll interval must be positive",
            ));
        }
        let workspace = workspace.into();
        let scan = move || Self::scan(&workspace, &exclusions);
        Self::start_worker(scan()?, interval, scan)
    }

    /// Build a complete snapshot, rejecting a partial scan if a note could not be read.
    pub fn scan(workspace: &Workspace, exclusions: &[PathBuf]) -> io::Result<Index> {
        let index = Index::build(workspace, exclusions)?;
        if let Some(error) = index
            .diagnostics()
            .iter()
            .find(|error| error.code == "read_failed")
        {
            return Err(io::Error::other(format!(
                "{}: {}",
                error.path, error.message
            )));
        }
        Ok(index)
    }

    fn start_worker(
        initial: Index,
        interval: Duration,
        mut scan: impl FnMut() -> io::Result<Index> + Send + 'static,
    ) -> io::Result<Self> {
        let state = Arc::new(Mutex::new(State {
            snapshot: Arc::new(initial),
            revision: 1,
            last_error: None,
        }));
        let (requests, receiver) = mpsc::channel::<Sender<io::Result<()>>>();
        let shared = Arc::downgrade(&state);
        thread::Builder::new()
            .name("igneous workspace".into())
            .spawn(move || loop {
                let response = match receiver.recv_timeout(interval) {
                    Ok(response) => Some(response),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if shared.strong_count() == 0 {
                    break;
                }
                let candidate = scan();
                let Some(shared) = shared.upgrade() else {
                    break;
                };
                let previous = Arc::clone(
                    &shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .snapshot,
                );
                let candidate = candidate.map(|index| (*previous != index).then_some(index));
                let result = {
                    let mut state = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    match candidate {
                        Ok(replacement) => {
                            state.last_error = None;
                            if let Some(index) = replacement {
                                state.revision += 1;
                                state.snapshot = Arc::new(index);
                            }
                            Ok(())
                        }
                        Err(error) => {
                            state.last_error = Some(error.to_string());
                            Err(error)
                        }
                    }
                };
                drop(previous);
                if let Some(response) = response {
                    let _ = response.send(result);
                }
            })?;
        Ok(Self { state, requests })
    }

    /// Borrow the latest published snapshot without waiting for filesystem I/O.
    pub fn snapshot(&self) -> Arc<Index> {
        self.status().0
    }

    /// Read the snapshot, its revision (starting at one), and whether the last scan failed.
    /// The revision changes only when the indexed data changes.
    pub fn status(&self) -> (Arc<Index>, u64, bool) {
        let state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        (
            Arc::clone(&state.snapshot),
            state.revision,
            state.last_error.is_some(),
        )
    }

    /// Return the latest failed scan's error, if a successful scan has not superseded it.
    pub fn last_error(&self) -> Option<String> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .last_error
            .clone()
    }

    /// Wait for a fresh scan. On a traversal failure the previous snapshot remains usable.
    pub fn refresh(&self) -> io::Result<()> {
        let (respond, response) = mpsc::channel();
        self.requests
            .send(respond)
            .map_err(|_| io::Error::new(ErrorKind::BrokenPipe, "workspace worker stopped"))?;
        response
            .recv()
            .map_err(|_| io::Error::new(ErrorKind::BrokenPipe, "workspace worker stopped"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropping_the_watcher_does_not_wait_for_io_or_run_a_queued_scan() {
        let timeout = Duration::from_secs(3);
        let (started, running) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let watcher = Watcher::start_worker(Index::default(), Duration::from_secs(60), move || {
            started.send(()).unwrap();
            let _ = blocked.recv();
            Ok(Index::default())
        })
        .unwrap();
        let (first, first_result) = mpsc::channel();
        watcher.requests.send(first).unwrap();
        running.recv_timeout(timeout).unwrap();
        let (queued, queued_result) = mpsc::channel();
        watcher.requests.send(queued).unwrap();
        assert_eq!(running.try_recv(), Err(mpsc::TryRecvError::Empty));

        let (dropped, done) = mpsc::channel();
        thread::spawn(move || {
            drop(watcher);
            dropped.send(()).unwrap();
        });
        let finished_before_release = done.recv_timeout(timeout);
        release.send(()).unwrap();
        assert!(
            finished_before_release.is_ok(),
            "drop waited for filesystem I/O"
        );
        assert!(matches!(
            first_result.recv_timeout(timeout),
            Err(RecvTimeoutError::Disconnected)
        ));
        assert!(matches!(
            queued_result.recv_timeout(timeout),
            Err(RecvTimeoutError::Disconnected)
        ));
        assert_eq!(
            running.recv_timeout(timeout),
            Err(RecvTimeoutError::Disconnected)
        );
    }
}
