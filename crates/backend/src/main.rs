use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::{
    mpsc::{self, SyncSender},
    Arc,
};

use igneous_core::{index::Index, labels::Filter, workspace::Workspace};
use serde_json::{json, Value};

const MAX_FRAME: usize = 1_048_576;
const MAX_WORK: usize = 64;

enum Event {
    Frame(Value),
    Closed(io::Result<()>),
    Scanned(io::Result<Index>),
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
        snapshot: None,
        last_id: 0,
        active: None,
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
    snapshot: Option<Index>,
    last_id: u32,
    active: Option<Option<u32>>,
    queue: VecDeque<u32>,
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
            "workspace/refresh" => {
                if self.queue.len() + usize::from(self.active.is_some()) >= MAX_WORK {
                    self.error(Some(id), -32004, "too many outstanding requests")?;
                } else {
                    self.queue.push_back(id);
                    self.start_next()?;
                }
            }
            "shutdown" => {
                if let Some(Some(active)) = self.active.take() {
                    self.error(Some(active), -32800, "request cancelled")?;
                }
                while let Some(queued) = self.queue.pop_front() {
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
        let root = Path::new(root);
        if !root.is_absolute() {
            self.error(Some(id), -32003, "workspace root must be absolute")?;
            return Ok(false);
        }
        match Workspace::resolve(root, Some(root), None) {
            Ok(workspace) => self.workspace = Some(Arc::new(workspace)),
            Err(error) => {
                self.error(Some(id), -32003, &error.to_string())?;
                return Ok(false);
            }
        }
        self.result(
            id,
            json!({"version":1,"methods":["shutdown","workspace/refresh"]}),
        )?;
        Ok(true)
    }

    fn start_next(&mut self) -> io::Result<()> {
        while self.active.is_none() {
            let Some(id) = self.queue.pop_front() else {
                break;
            };
            let workspace = Arc::clone(self.workspace.as_ref().expect("initialized workspace"));
            let send = self.send.clone();
            match std::thread::Builder::new()
                .name("igneous refresh".into())
                .spawn(move || {
                    let mut result = Index::build(&workspace, &[]);
                    if let Ok(index) = &result {
                        if let Some(error) = index
                            .diagnostics()
                            .iter()
                            .find(|error| error.code == "read_failed")
                        {
                            result = Err(io::Error::other(format!(
                                "{}: {}",
                                error.path, error.message
                            )));
                        }
                    }
                    let _ = send.send(Event::Scanned(result));
                }) {
                Ok(_) => self.active = Some(Some(id)),
                Err(error) => self.error(Some(id), -32603, &error.to_string())?,
            }
        }
        Ok(())
    }

    fn publish(&mut self, scan: io::Result<Index>) -> io::Result<()> {
        if let Some(Some(id)) = self.active.take() {
            match scan {
                Ok(index) => {
                    let count = index.documents(Filter::default()).count();
                    self.snapshot = Some(index);
                    self.result(id, json!({"documents":count}))?;
                }
                Err(error) => self.error(Some(id), -32003, &error.to_string())?,
            }
        }
        self.start_next()
    }

    fn cancel(&mut self, id: u32) -> io::Result<()> {
        if self.active == Some(Some(id)) {
            self.active = Some(None);
        } else if let Some(index) = self.queue.iter().position(|&queued| queued == id) {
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

fn request_id(value: &Value) -> Option<u32> {
    value
        .as_u64()
        .filter(|&id| (1..=i32::MAX as u64).contains(&id))
        .map(|id| id as u32)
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
            snapshot: None,
            last_id: 3,
            active: Some(Some(2)),
            queue: VecDeque::from([3]),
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
        session.publish(Ok(Index::default())).unwrap();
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
