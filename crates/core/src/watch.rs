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
    requests: Sender<RefreshRequest>,
}

/// Share the decision to cancel or publish one explicit refresh.
#[derive(Clone, Default)]
pub struct RefreshGate(Arc<Mutex<RefreshState>>);

#[derive(Default, PartialEq)]
enum RefreshState {
    #[default]
    Pending,
    Cancelled,
    Complete,
}

impl RefreshGate {
    /// Cancel before publication. Once publication begins, completion wins.
    pub fn cancel(&self) -> bool {
        let mut state = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if *state != RefreshState::Pending {
            return false;
        }
        *state = RefreshState::Cancelled;
        true
    }
}

struct RefreshRequest {
    gate: RefreshGate,
    response: Sender<io::Result<Arc<Index>>>,
}

struct State {
    snapshot: Arc<Index>,
    revision: u64,
    last_error: Option<String>,
}

impl State {
    fn publish(&mut self, candidate: io::Result<Option<Index>>) -> io::Result<Arc<Index>> {
        match candidate {
            Ok(replacement) => {
                self.last_error = None;
                if let Some(index) = replacement {
                    self.revision += 1;
                    self.snapshot = Arc::new(index);
                }
                Ok(Arc::clone(&self.snapshot))
            }
            Err(error) => {
                self.last_error = Some(error.to_string());
                Err(error)
            }
        }
    }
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
        let scan = move || Index::build(&workspace, &exclusions);
        Self::start_worker(scan()?, interval, scan)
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
        let (requests, receiver) = mpsc::channel::<RefreshRequest>();
        let shared = Arc::downgrade(&state);
        thread::Builder::new()
            .name("igneous workspace".into())
            .spawn(move || loop {
                let request = match receiver.recv_timeout(interval) {
                    Ok(request) => Some(request),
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
                let publish = || {
                    shared
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .publish(candidate)
                };
                if let Some(request) = request {
                    let result = {
                        let mut state = request
                            .gate
                            .0
                            .lock()
                            .unwrap_or_else(|error| error.into_inner());
                        if *state != RefreshState::Pending {
                            Err(io::Error::new(ErrorKind::Interrupted, "refresh cancelled"))
                        } else {
                            *state = RefreshState::Complete;
                            publish()
                        }
                    };
                    let _ = request.response.send(result);
                } else {
                    let _ = publish();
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
        self.refresh_with(RefreshGate::default()).map(|_| ())
    }

    /// Wait for a fresh scan and return the snapshot it published. Cancellation
    /// before publication leaves both the snapshot and its stale status unchanged.
    pub fn refresh_with(&self, gate: RefreshGate) -> io::Result<Arc<Index>> {
        let (send, receive) = mpsc::channel();
        self.requests
            .send(RefreshRequest {
                gate,
                response: send,
            })
            .map_err(|_| io::Error::new(ErrorKind::BrokenPipe, "workspace worker stopped"))?;
        receive
            .recv()
            .map_err(|_| io::Error::new(ErrorKind::BrokenPipe, "workspace worker stopped"))?
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelling_a_paused_refresh_discards_its_candidate_and_preserves_polling() {
        let root = std::env::temp_dir().join(format!("igneous cancel scan {}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let candidates = {
            std::fs::write(root.join("new.md"), "# New").unwrap();
            let workspace = Workspace::resolve(&root, Some(&root), None).unwrap();
            [
                Index::build(&workspace, &[]).unwrap(),
                Index::build(&workspace, &[]).unwrap(),
            ]
        };
        std::fs::remove_dir_all(root).unwrap();
        let mut candidates = candidates.into_iter();
        let (started, running) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let watcher =
            Watcher::start_worker(Index::default(), Duration::from_millis(200), move || {
                if let Some(candidate) = candidates.next() {
                    started.send(()).unwrap();
                    blocked.recv().unwrap();
                    Ok(candidate)
                } else {
                    Err(io::Error::other("end of fixture"))
                }
            })
            .unwrap();
        let gate = RefreshGate::default();
        let (send, result) = mpsc::channel();
        watcher
            .requests
            .send(RefreshRequest {
                gate: gate.clone(),
                response: send,
            })
            .unwrap();
        let timeout = Duration::from_secs(3);
        running.recv_timeout(timeout).unwrap();
        assert!(gate.cancel());
        release.send(()).unwrap();
        assert_eq!(
            result.recv_timeout(timeout).unwrap().unwrap_err().kind(),
            ErrorKind::Interrupted
        );
        running.recv_timeout(timeout).unwrap();
        assert_eq!(watcher.status().1, 1);
        assert_eq!(*watcher.snapshot(), Index::default());
        assert!(!watcher.status().2);
        release.send(()).unwrap();
        let expires = std::time::Instant::now() + timeout;
        while watcher.status().1 == 1 {
            assert!(
                std::time::Instant::now() < expires,
                "automatic poll did not publish"
            );
            thread::sleep(Duration::from_millis(5));
        }
        assert!(watcher
            .snapshot()
            .documents(crate::labels::Filter::default())
            .any(|doc| doc.path == "new.md"));
    }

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
        watcher
            .requests
            .send(RefreshRequest {
                gate: RefreshGate::default(),
                response: first,
            })
            .unwrap();
        running.recv_timeout(timeout).unwrap();
        let (queued, queued_result) = mpsc::channel();
        watcher
            .requests
            .send(RefreshRequest {
                gate: RefreshGate::default(),
                response: queued,
            })
            .unwrap();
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
