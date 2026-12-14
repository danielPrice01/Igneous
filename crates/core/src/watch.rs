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
    last_error: Option<String>,
}

impl Watcher {
    /// Build the first snapshot synchronously, then poll after each idle interval.
    pub fn start(
        workspace: Workspace,
        exclusions: Vec<PathBuf>,
        interval: Duration,
    ) -> io::Result<Self> {
        if interval.is_zero() {
            return Err(io::Error::new(
                ErrorKind::InvalidInput,
                "poll interval must be positive",
            ));
        }
        let initial = Index::build(&workspace, &exclusions)?;
        Self::start_worker(initial, interval, move || {
            Index::build(&workspace, &exclusions)
        })
    }

    fn start_worker(
        initial: Index,
        interval: Duration,
        mut scan: impl FnMut() -> io::Result<Index> + Send + 'static,
    ) -> io::Result<Self> {
        let state = Arc::new(Mutex::new(State {
            snapshot: Arc::new(initial),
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
                let (result, previous) = {
                    let mut state = shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner());
                    match candidate {
                        Ok(index) => {
                            state.last_error = None;
                            let previous = std::mem::replace(&mut state.snapshot, Arc::new(index));
                            (Ok(()), Some(previous))
                        }
                        Err(error) => {
                            state.last_error = Some(error.to_string());
                            (Err(error), None)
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
        Arc::clone(
            &self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .snapshot,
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
