use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::time::Duration;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Backend {
    root: PathBuf,
    child: Child,
    input: ChildStdin,
    replies: mpsc::Receiver<Value>,
}

impl Backend {
    fn start() -> Self {
        let root = std::env::temp_dir().join(format!(
            "igneous backend 風 {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_igneous-backend"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = child.stdout.take().unwrap();
        let (send, replies) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines() {
                if send
                    .send(serde_json::from_str(&line.unwrap()).unwrap())
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            root,
            child,
            input,
            replies,
        }
    }

    fn request(id: u32, method: &str, params: Value) -> Value {
        json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
    }

    fn init(&self, versions: &[u32]) -> Value {
        Self::request(
            1,
            "initialize",
            json!({"versions":versions,"root":self.root}),
        )
    }

    fn send(&mut self, message: Value) {
        writeln!(self.input, "{message}").unwrap();
    }

    fn reply(&self) -> Value {
        self.replies.recv_timeout(Duration::from_secs(5)).unwrap()
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn fragmented_handshake_coalesced_requests_and_shutdown() {
    let mut backend = Backend::start();
    let frame = backend.init(&[2, 1]).to_string() + "\n";
    for byte in frame.bytes() {
        backend.input.write_all(&[byte]).unwrap();
    }
    let reply = backend.reply();
    assert_eq!(
        reply,
        json!({"jsonrpc":"2.0","id":1,"result":{"version":1,"methods":["shutdown","workspace/refresh"]}})
    );
    fs::write(backend.root.join("one.md"), "# One").unwrap();
    let refresh = Backend::request(2, "workspace/refresh", json!({}));
    let unknown = Backend::request(3, "unknown", json!({}));
    write!(backend.input, "{refresh}\n{unknown}\n").unwrap();
    let mut replies = [backend.reply(), backend.reply()];
    replies.sort_by_key(|reply| reply["id"].as_u64());
    assert_eq!(replies[0]["result"], json!({"documents":1}));
    assert_eq!(replies[1]["error"]["code"], -32601);
    fs::write(backend.root.join("two.md"), "# Two").unwrap();
    backend.send(Backend::request(4, "workspace/refresh", json!({})));
    assert_eq!(backend.reply()["result"]["documents"], 2);
    backend.send(Backend::request(5, "shutdown", json!({})));
    assert_eq!(
        backend.reply(),
        json!({"jsonrpc":"2.0","id":5,"result":null})
    );
    assert!(matches!(
        backend.replies.recv_timeout(Duration::from_secs(5)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn version_mismatch_and_duplicate_ids_are_terminal() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[2]));
    assert_eq!(
        backend.reply()["error"],
        json!({
            "code":-32001,"message":"unsupported application version","data":{"supported":[1]}
        })
    );
    assert!(matches!(
        backend.replies.recv_timeout(Duration::from_secs(5)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));

    let mut restarted = Backend::start();
    restarted.send(restarted.init(&[1]));
    assert_eq!(restarted.reply()["result"]["version"], 1);
    restarted.send(Backend::request(1, "workspace/refresh", json!({})));
    assert!(matches!(
        restarted.replies.recv_timeout(Duration::from_secs(5)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}

#[test]
fn bounded_frames_and_invalid_json_fail_closed() {
    let mut backend = Backend::start();
    let mut frame = backend.init(&[1]).to_string();
    frame.push_str(&" ".repeat(1_048_576 - frame.len()));
    writeln!(backend.input, "{frame}").unwrap();
    assert_eq!(backend.reply()["result"]["version"], 1);
    let _ = backend.input.write_all(&vec![b' '; 1_048_577]);
    assert!(matches!(
        backend.replies.recv_timeout(Duration::from_secs(5)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));

    let mut backend = Backend::start();
    backend.input.write_all(b"{broken}\n").unwrap();
    assert!(matches!(
        backend.replies.recv_timeout(Duration::from_secs(5)),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
}
