use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::{
    mpsc::{self, SyncSender},
    Arc,
};
use std::time::Duration;

use igneous_core::{
    completion::{document_links, heading_links},
    graph::Graph,
    index::Index,
    labels::Filter,
    links::{self, CursorLink, Problem},
    watch::{RefreshGate, Watcher},
    workspace::Workspace,
};
use serde_json::{json, Value};

mod pick;

const MAX_FRAME: usize = 1_048_576;
const MAX_WORK: usize = 64;
const MAX_PATHS: usize = 16;
const MAX_PATH_BYTES: usize = 4096;
const WORKSPACE_POLL: Duration = Duration::from_millis(500);

enum Event {
    Frame(Value),
    Closed(io::Result<()>),
    Scanned(io::Result<Arc<Index>>),
    Watched(io::Result<Watcher>, Vec<String>),
    LinkResolved(io::Result<CursorLink>),
    Queried(io::Result<Option<Value>>),
}

enum Work {
    Refresh,
    Pick(pick::Query),
    Watch(Vec<String>),
    CompleteLink {
        source: String,
        query: String,
    },
    CompleteHeading {
        source: String,
        target: String,
        query: String,
        wiki: bool,
    },
    FollowLink {
        source: String,
        line: usize,
        column: usize,
    },
}

fn main() -> ExitCode {
    if let Err(error) = run() {
        eprintln!("igneous-backend: {error}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

fn run() -> io::Result<()> {
    let (send, events) = mpsc::sync_channel(MAX_WORK);
    let input = send.clone();
    std::thread::Builder::new()
        .name("igneous protocol input".into())
        .spawn(move || {
            let result = read_frames(&mut io::stdin().lock(), &input);
            let _ = input.send(Event::Closed(result));
        })?;
    let stdout = io::stdout();
    let mut session = Session {
        send,
        output: stdout.lock(),
        workspace: None,
        watcher: None,
        snapshot: None,
        last_id: 0,
        active: None,
        refresh_gate: None,
        queue: VecDeque::new(),
    };
    for event in events {
        match event {
            Event::Frame(value) => {
                if !session.handle(value)? {
                    return Ok(());
                }
            }
            Event::Closed(result) => return result,
            Event::Scanned(result) => session.publish(result)?,
            Event::Watched(result, paths) => session.publish_watch(result, &paths)?,
            Event::LinkResolved(result) => session.publish_link(result)?,
            Event::Queried(result) => session.publish_query(result)?,
        }
    }
    Ok(())
}

fn read_frames(input: &mut impl BufRead, send: &SyncSender<Event>) -> io::Result<()> {
    let mut frame = Vec::new();
    loop {
        let bytes = input.fill_buf()?;
        if bytes.is_empty() {
            return Ok(());
        }
        let lf = bytes.iter().position(|&byte| byte == b'\n');
        let payload = lf.unwrap_or(bytes.len());
        if frame.len() + payload > MAX_FRAME {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "frame exceeds byte limit",
            ));
        }
        frame.extend_from_slice(&bytes[..payload]);
        input.consume(payload + usize::from(lf.is_some()));
        if lf.is_some() {
            let value: Value = serde_json::from_slice(&frame)?;
            if send.send(Event::Frame(value)).is_err() {
                return Ok(());
            }
            frame.clear();
        }
    }
}

struct Session<W> {
    send: SyncSender<Event>,
    output: W,
    workspace: Option<Arc<Workspace>>,
    watcher: Option<Arc<Watcher>>,
    snapshot: Option<Arc<Index>>,
    last_id: u32,
    active: Option<Option<u32>>,
    refresh_gate: Option<RefreshGate>,
    queue: VecDeque<(u32, Work)>,
}

impl<W: Write> Session<W> {
    fn handle(&mut self, value: Value) -> io::Result<bool> {
        let id = value.get("id").and_then(request_id);
        if let Some(id) = id {
            if id <= self.last_id {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "duplicate or out-of-order request ID",
                ));
            }
            self.last_id = id;
        }
        let (Some(method), Some(params)) = (value["method"].as_str(), value["params"].as_object())
        else {
            self.error(id, -32600, "invalid request envelope")?;
            return Ok(id.is_some());
        };
        if value["jsonrpc"] != "2.0" || (value.get("id").is_some() && id.is_none()) {
            self.error(id, -32600, "invalid request envelope")?;
            return Ok(id.is_some());
        }
        let Some(id) = id else {
            if method == "$/cancelRequest" {
                if let Some(cancel) = params.get("id").and_then(request_id) {
                    self.cancel(cancel)?;
                }
            }
            return Ok(true);
        };
        if self.workspace.is_none() {
            if method != "initialize" {
                self.error(Some(id), -32002, "initialize first")?;
                return Ok(true);
            }
            return self.initialize(id, &value["params"]);
        }
        match method {
            "initialize" => self.error(Some(id), -32002, "already initialized")?,
            "workspace/refresh" | "shutdown" if !params.is_empty() => {
                self.error(Some(id), -32602, "expected empty params")?;
            }
            "workspace/graph" => self.graph(id, params)?,
            "workspace/pick" => match pick::Query::parse(params) {
                Some(query) => self.enqueue(id, Work::Pick(query))?,
                None => self.error(Some(id), -32602, "invalid picker parameters")?,
            },
            "workspace/completeHeading" => match heading_completion(params) {
                Some(work) => self.enqueue(id, work)?,
                None => self.error(
                    Some(id),
                    -32602,
                    "expected source, target path, query and wiki flag",
                )?,
            },
            "workspace/completeLink" => match link_completion(params) {
                Some(work) => self.enqueue(id, work)?,
                None => self.error(Some(id), -32602, "expected a source path and string query")?,
            },
            "workspace/followLink" => match follow_link(params) {
                Some(work) => self.enqueue(id, work)?,
                None => self.error(
                    Some(id),
                    -32602,
                    "expected source, positive line and nonnegative column",
                )?,
            },
            "workspace/refresh" => self.enqueue(id, Work::Refresh)?,
            "workspace/watch" => {
                if let Some(paths) = watch_paths(params) {
                    self.enqueue(id, Work::Watch(paths))?;
                } else {
                    self.error(
                        Some(id),
                        -32602,
                        "expected up to 16 nonempty paths of at most 4096 bytes",
                    )?;
                }
            }
            "shutdown" => {
                if let Some(Some(active)) = self.active.take() {
                    if let Some(gate) = &self.refresh_gate {
                        gate.cancel();
                    }
                    self.error(Some(active), -32800, "request cancelled")?;
                }
                while let Some((queued, _)) = self.queue.pop_front() {
                    self.error(Some(queued), -32800, "request cancelled")?;
                }
                self.result(id, Value::Null)?;
                return Ok(false);
            }
            _ => self.error(Some(id), -32601, "unknown method")?,
        }
        Ok(true)
    }

    fn initialize(&mut self, id: u32, params: &Value) -> io::Result<bool> {
        let (Some(versions), Some(root)) = (params["versions"].as_array(), params["root"].as_str())
        else {
            self.error(Some(id), -32602, "expected versions and root")?;
            return Ok(true);
        };
        if versions.is_empty() || !versions.iter().all(|version| version.as_u64().is_some()) {
            self.error(
                Some(id),
                -32602,
                "expected a nonempty array of integer versions",
            )?;
            return Ok(true);
        }
        if !versions.iter().any(|version| version == 1) {
            self.write(json!({"jsonrpc":"2.0","id":id,"error":{
                "code":-32001,"message":"unsupported application version","data":{"supported":[1]}
            }}))?;
            return Ok(false);
        }
        let discover = match params.get("discover") {
            None => false,
            Some(Value::Bool(discover)) => *discover,
            Some(_) => {
                self.error(Some(id), -32602, "discover must be a boolean")?;
                return Ok(true);
            }
        };
        let root = Path::new(root);
        if !root.is_absolute() {
            self.error(Some(id), -32003, "workspace root must be absolute")?;
            return Ok(false);
        }
        let workspace = match Workspace::configured(root, (!discover).then_some(root)) {
            Ok(workspace) => workspace,
            Err(error) => {
                self.error(Some(id), -32003, &error.to_string())?;
                return Ok(false);
            }
        };
        let mut result = json!({
            "version":1,
            "methods":["shutdown","workspace/completeHeading","workspace/completeLink","workspace/followLink","workspace/graph","workspace/pick","workspace/refresh","workspace/watch"],
            "capabilities":{"graph_labels":true,"graph_center":true}
        });
        if params.get("discover").is_some() {
            let Some(root) = workspace.root().to_str() else {
                self.error(Some(id), -32003, "resolved workspace path is not UTF-8")?;
                return Ok(false);
            };
            #[cfg(windows)]
            let root = root.strip_prefix(r"\\?\").unwrap_or(root);
            result["root"] = json!(root);
        }
        self.workspace = Some(Arc::new(workspace));
        self.result(id, result)?;
        Ok(true)
    }

    fn graph(&mut self, id: u32, params: &serde_json::Map<String, Value>) -> io::Result<()> {
        let (Some(all), Some(any), Some(exclude)) = (
            graph_labels(params.get("all")),
            graph_labels(params.get("any")),
            graph_labels(params.get("exclude")),
        ) else {
            return self.error(
                Some(id),
                -32602,
                "graph filters must be arrays of nonempty labels without surrounding whitespace",
            );
        };
        if params.keys().any(|key| {
            !matches!(
                key.as_str(),
                "all" | "any" | "exclude" | "include_labels" | "center"
            )
        }) {
            return self.error(Some(id), -32602, "unknown graph parameter");
        }
        let include_labels = match params.get("include_labels") {
            None => false,
            Some(Value::Bool(include_labels)) => *include_labels,
            Some(_) => {
                return self.error(Some(id), -32602, "include_labels must be a boolean");
            }
        };
        let center = match params.get("center") {
            None => None,
            Some(Value::String(path)) if !path.is_empty() => Some(path.as_str()),
            Some(_) => return self.error(Some(id), -32602, "center must be a nonempty path"),
        };
        let live = self.watcher.as_ref().map(|watcher| watcher.snapshot());
        let Some(snapshot) = live.as_deref().or(self.snapshot.as_deref()) else {
            return self.error(
                Some(id),
                -32002,
                "no workspace snapshot; watch or refresh first",
            );
        };
        let filter = Filter {
            all: &all,
            any: &any,
            exclude: &exclude,
        };
        let graph = if let Some(center) = center {
            let Some(graph) = Graph::local(snapshot, center, filter) else {
                return self.error(Some(id), -32006, "center is not in the filtered workspace");
            };
            graph
        } else {
            Graph::filtered(snapshot, filter)
        };
        let nodes: Vec<_> = graph.nodes.iter().map(|document| &document.path).collect();
        let edges: Vec<_> = graph
            .edges
            .iter()
            .map(|edge| json!({"from":edge.from,"to":edge.to}))
            .collect();
        let mut result = json!({"nodes":nodes,"edges":edges});
        if include_labels {
            let labels = graph
                .nodes
                .iter()
                .filter_map(|document| {
                    document
                        .primary_label()
                        .map(|label| (document.path.clone(), Value::String(label.into())))
                })
                .collect();
            result["labels"] = Value::Object(labels);
        }
        self.result(id, result)
    }

    fn enqueue(&mut self, id: u32, work: Work) -> io::Result<()> {
        if self.queue.len() + usize::from(self.active.is_some()) >= MAX_WORK {
            return self.error(Some(id), -32004, "too many outstanding requests");
        }
        self.queue.push_back((id, work));
        self.start_next()
    }

    fn start_next(&mut self) -> io::Result<()> {
        while self.active.is_none() {
            let Some((id, work)) = self.queue.pop_front() else {
                break;
            };
            if let (Work::Watch(paths), Some(watcher)) = (&work, &self.watcher) {
                self.watch_status(id, watcher.status(), paths)?;
                continue;
            }
            let workspace = Arc::clone(self.workspace.as_ref().expect("initialized workspace"));
            let watcher = self.watcher.clone();
            let gate =
                (matches!(work, Work::Refresh) && watcher.is_some()).then(RefreshGate::default);
            let worker_gate = gate.clone();
            let send = self.send.clone();
            match std::thread::Builder::new()
                .name("igneous index request".into())
                .spawn(move || {
                    let event = match work {
                        Work::Refresh => {
                            let scan = match (watcher, worker_gate) {
                                (Some(watcher), Some(gate)) => watcher.refresh_with(gate),
                                _ => Index::build(&workspace, &[]).map(Arc::new),
                            };
                            Event::Scanned(scan.and_then(check_refresh_reads))
                        }
                        Work::Watch(paths) => Event::Watched(
                            Watcher::start(workspace, Vec::new(), WORKSPACE_POLL),
                            paths,
                        ),
                        Work::FollowLink {
                            source,
                            line,
                            column,
                        } => {
                            Event::LinkResolved(links::at_cursor(&workspace, &source, line, column))
                        }
                        Work::Pick(query) => Event::Queried(query.run(&workspace)),
                        Work::CompleteLink { source, query } => {
                            Event::Queried(complete_link(&workspace, &source, &query))
                        }
                        Work::CompleteHeading {
                            source,
                            target,
                            query,
                            wiki,
                        } => Event::Queried(complete_heading(
                            &workspace, &source, &target, &query, wiki,
                        )),
                    };
                    let _ = send.send(event);
                }) {
                Ok(_) => {
                    self.active = Some(Some(id));
                    self.refresh_gate = gate;
                }
                Err(error) => self.error(Some(id), -32603, &error.to_string())?,
            }
        }
        Ok(())
    }

    fn publish(&mut self, scan: io::Result<Arc<Index>>) -> io::Result<()> {
        self.refresh_gate = None;
        if let Some(Some(id)) = self.active.take() {
            match scan {
                Ok(index) => {
                    let count = index.documents(Filter::default()).count();
                    if self.watcher.is_none() {
                        self.snapshot = Some(index);
                    }
                    self.result(id, json!({"documents":count}))?;
                }
                Err(error) => self.error(Some(id), -32003, &error.to_string())?,
            }
        }
        self.start_next()
    }

    fn publish_watch(&mut self, result: io::Result<Watcher>, paths: &[String]) -> io::Result<()> {
        if let Some(Some(id)) = self.active.take() {
            match result {
                Ok(watcher) => {
                    self.watch_status(id, watcher.status(), paths)?;
                    self.watcher = Some(Arc::new(watcher));
                    self.snapshot = None;
                }
                Err(error) => self.error(Some(id), -32003, &error.to_string())?,
            }
        }
        self.start_next()
    }

    fn publish_link(&mut self, result: io::Result<CursorLink>) -> io::Result<()> {
        if let Some(Some(id)) = self.active.take() {
            match result {
                Ok(CursorLink::None) => self.result(id, Value::Null)?,
                Ok(CursorLink::Unresolved(problem)) => {
                    let code = match problem {
                        Problem::InvalidDestination => "invalid_destination",
                        Problem::EscapesWorkspace => "escapes_workspace",
                        Problem::MissingNote => "missing_note",
                        Problem::AmbiguousNote => "ambiguous_note",
                        Problem::MissingHeading => "missing_heading",
                        Problem::AmbiguousHeading => "ambiguous_heading",
                    };
                    self.result(id, json!({"problem":code}))?;
                }
                Ok(CursorLink::Resolved {
                    source_text,
                    target,
                    target_text,
                }) => self.result(
                    id,
                    json!({
                        "path":target.path,
                        "heading_line":target.heading_line,
                        "source_text":source_text,
                        "target_text":target_text
                    }),
                )?,
                Err(error) => self.error(Some(id), -32003, &error.to_string())?,
            }
        }
        self.start_next()
    }

    fn publish_query(&mut self, result: io::Result<Option<Value>>) -> io::Result<()> {
        if let Some(Some(id)) = self.active.take() {
            match result {
                Ok(Some(result)) => self.result(id, result)?,
                Ok(None) => self.error(
                    Some(id),
                    -32006,
                    "source or linked note could not be resolved in the workspace",
                )?,
                Err(error) => self.error(Some(id), -32003, &error.to_string())?,
            }
        }
        self.start_next()
    }

    fn watch_status(
        &mut self,
        id: u32,
        (snapshot, revision, stale): (Arc<Index>, u64, bool),
        paths: &[String],
    ) -> io::Result<()> {
        let mut contains = vec![false; paths.len()];
        let mut count = 0;
        for doc in snapshot.documents(Filter::default()) {
            count += 1;
            for (path, found) in paths.iter().zip(&mut contains) {
                *found |= doc.path == *path;
            }
        }
        let mut result = json!({"documents":count,"revision":revision,"stale":stale});
        if !paths.is_empty() {
            result["contains"] = json!(contains);
        }
        self.result(id, result)
    }

    fn cancel(&mut self, id: u32) -> io::Result<()> {
        if self.active == Some(Some(id)) {
            if self
                .refresh_gate
                .as_ref()
                .is_some_and(|gate| !gate.cancel())
            {
                return Ok(());
            }
            self.active = Some(None);
        } else if let Some(index) = self.queue.iter().position(|(queued, _)| *queued == id) {
            self.queue.remove(index);
        } else {
            return Ok(());
        }
        self.error(Some(id), -32800, "request cancelled")
    }

    fn result(&mut self, id: u32, result: Value) -> io::Result<()> {
        self.write(json!({"jsonrpc":"2.0","id":id,"result":result}))
    }

    fn error(&mut self, id: Option<u32>, code: i32, message: &str) -> io::Result<()> {
        self.write(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}))
    }

    fn write(&mut self, response: Value) -> io::Result<()> {
        let encoded = serde_json::to_vec(&response)?;
        if encoded.len() > MAX_FRAME {
            return self.error(
                response["id"].as_u64().map(|id| id as u32),
                -32005,
                "response exceeds byte limit",
            );
        }
        self.output.write_all(&encoded)?;
        self.output.write_all(b"\n")?;
        self.output.flush()
    }
}

fn check_refresh_reads(index: Arc<Index>) -> io::Result<Arc<Index>> {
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

fn complete_link(workspace: &Workspace, source: &str, query: &str) -> io::Result<Option<Value>> {
    let index = Index::build(workspace, &[])?;
    Ok(document_links(&index, source, query).map(|matches| {
        let items: Vec<_> = matches
            .into_iter()
            .map(|suggestion| {
                let title: String = suggestion.document.title.chars().take(160).collect();
                json!({
                    "path":suggestion.document.path,
                    "title":title,
                    "destination":suggestion.destination
                })
            })
            .collect();
        json!({"items":items})
    }))
}

fn complete_heading(
    workspace: &Workspace,
    source: &str,
    target: &str,
    query: &str,
    wiki: bool,
) -> io::Result<Option<Value>> {
    Ok(
        heading_links(workspace, source, target, query, wiki)?.map(|headings| {
            let items: Vec<_> = headings
                .items
                .into_iter()
                .map(|heading| {
                    json!({
                    "path":headings.path,
                    "title":heading.id,
                    "destination":heading.destination
                    })
                })
                .collect();
            json!({"items":items})
        }),
    )
}

fn graph_labels(value: Option<&Value>) -> Option<Vec<&str>> {
    let Some(value) = value else {
        return Some(Vec::new());
    };
    value
        .as_array()?
        .iter()
        .map(|label| {
            label
                .as_str()
                .filter(|label| !label.is_empty() && label.trim() == *label)
        })
        .collect()
}

fn watch_paths(params: &serde_json::Map<String, Value>) -> Option<Vec<String>> {
    if params.is_empty() {
        return Some(Vec::new());
    }
    let paths = params.get("paths")?.as_array()?;
    if params.len() != 1 || paths.len() > MAX_PATHS {
        return None;
    }
    paths
        .iter()
        .map(|path| {
            path.as_str()
                .filter(|path| !path.is_empty() && path.len() <= MAX_PATH_BYTES)
                .map(str::to_owned)
        })
        .collect()
}

fn request_id(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .filter(|&id| (1..=i32::MAX as u64).contains(&id))
        .map(|id| id as u32)
}

fn follow_link(params: &serde_json::Map<String, Value>) -> Option<Work> {
    if params.len() != 3 {
        return None;
    }
    let source = source_path(params)?;
    let line = usize::try_from(params.get("line")?.as_u64()?).ok()?;
    let column = usize::try_from(params.get("column")?.as_u64()?).ok()?;
    (line > 0).then(|| Work::FollowLink {
        source: source.into(),
        line,
        column,
    })
}

fn link_completion(params: &serde_json::Map<String, Value>) -> Option<Work> {
    if params.len() != 2 {
        return None;
    }
    let source = source_path(params)?;
    let query = params.get("query")?.as_str()?;
    (query.len() <= MAX_PATH_BYTES).then(|| Work::CompleteLink {
        source: source.into(),
        query: query.into(),
    })
}

fn heading_completion(params: &serde_json::Map<String, Value>) -> Option<Work> {
    if params.len() != 4 {
        return None;
    }
    let source = source_path(params)?;
    let target = params.get("target")?.as_str()?;
    let query = params.get("query")?.as_str()?;
    let wiki = params.get("wiki")?.as_bool()?;
    (target.len() <= MAX_PATH_BYTES
        && query.len() <= MAX_PATH_BYTES
        && !target.contains(['#', '\0']))
    .then(|| Work::CompleteHeading {
        source: source.into(),
        target: target.into(),
        query: query.into(),
        wiki,
    })
}

fn source_path(params: &serde_json::Map<String, Value>) -> Option<&str> {
    params
        .get("source")?
        .as_str()
        .filter(|path| !path.is_empty() && path.len() <= MAX_PATH_BYTES && !path.contains('\0'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session<Vec<u8>> {
        let (send, _) = mpsc::sync_channel(MAX_WORK);
        let directory = std::env::current_dir().unwrap();
        Session {
            send,
            output: Vec::new(),
            workspace: Some(Arc::new(
                Workspace::resolve(&directory, Some(&directory), None).unwrap(),
            )),
            watcher: None,
            snapshot: None,
            last_id: 3,
            active: Some(Some(2)),
            refresh_gate: None,
            queue: VecDeque::from([(3, Work::Refresh)]),
        }
    }

    fn replies(session: &Session<Vec<u8>>) -> Vec<Value> {
        session
            .output
            .split(|&byte| byte == b'\n')
            .filter(|frame| !frame.is_empty())
            .map(|frame| serde_json::from_slice(frame).unwrap())
            .collect()
    }

    #[test]
    fn cancellation_discards_in_flight_results_and_removes_queued_work() {
        let mut session = session();
        for id in [3, 2, 2, 99] {
            assert!(session
                .handle(json!({"jsonrpc":"2.0","method":"$/cancelRequest","params":{"id":id}}))
                .unwrap());
        }
        session.publish(Ok(Arc::new(Index::default()))).unwrap();
        assert!(session.snapshot.is_none());
        assert!(session.active.is_none());
        let replies = replies(&session);
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[0]["id"], 3);
        assert_eq!(replies[1]["id"], 2);
        assert!(replies.iter().all(|reply| reply["error"]["code"] == -32800));
    }

    #[test]
    fn shutdown_replies_to_pending_requests_before_exiting() {
        let mut session = session();
        assert!(!session
            .handle(json!({"jsonrpc":"2.0","id":4,"method":"shutdown","params":{}}))
            .unwrap());
        let replies = replies(&session);
        assert_eq!(replies.len(), 3);
        assert_eq!(replies[0]["error"]["code"], -32800);
        assert_eq!(replies[1]["error"]["code"], -32800);
        assert_eq!(replies[2], json!({"jsonrpc":"2.0","id":4,"result":null}));
    }

    #[test]
    fn eof_does_not_execute_a_partial_frame() {
        let (send, receive) = mpsc::sync_channel(MAX_WORK);
        read_frames(&mut &b"{\"jsonrpc\":\"2.0\"}"[..], &send).unwrap();
        assert!(matches!(receive.try_recv(), Err(mpsc::TryRecvError::Empty)));
    }
}
