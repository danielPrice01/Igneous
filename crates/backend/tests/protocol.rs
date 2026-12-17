use serde_json::{json, Value};
use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Backend {
    root: PathBuf,
    child: Child,
    input: ChildStdin,
    replies: mpsc::Receiver<Value>,
}

impl Backend {
    fn start() -> Self {
        Self::start_with_config(false)
    }

    fn start_with_config(configured: bool) -> Self {
        let root = std::env::temp_dir().join(format!(
            "igneous backend 風 {}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_igneous-backend"));
        command.env_remove("IGNEOUS_CONFIG");
        if configured {
            command.env("IGNEOUS_CONFIG", root.join("config.yaml"));
        }
        let mut child = command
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

    fn call(&mut self, id: u32, method: &str, params: Value) -> Value {
        self.send(Self::request(id, method, params));
        let reply = self.reply();
        assert_eq!(reply["id"], id);
        reply
    }
}

#[test]
fn configured_backend_reports_the_resolved_root_and_indexes_it() {
    let mut backend = Backend::start_with_config(true);
    fs::create_dir(backend.root.join("configured")).unwrap();
    fs::write(
        backend.root.join("config.yaml"),
        "workspace: configured\nexclude: [skip.md]\n",
    )
    .unwrap();
    fs::write(backend.root.join("configured/keep.md"), "# Keep").unwrap();
    fs::write(backend.root.join("configured/skip.md"), "# Skip").unwrap();
    fs::write(
        backend.root.join("elsewhere.md"),
        "# Not in the configured root",
    )
    .unwrap();
    let mut init = backend.init(&[1]);
    init["params"]["discover"] = json!(true);
    backend.send(init);
    let response = backend.reply();
    let actual = PathBuf::from(response["result"]["root"].as_str().unwrap());
    assert_eq!(
        actual.canonicalize().unwrap(),
        backend.root.join("configured").canonicalize().unwrap()
    );
    assert_eq!(
        backend.call(2, "workspace/refresh", json!({}))["result"],
        json!({"documents": 1})
    );
    assert_eq!(
        backend.call(3, "workspace/graph", json!({}))["result"]["nodes"],
        json!(["keep.md"])
    );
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
        json!({
            "jsonrpc":"2.0",
            "id":1,
            "result":{
                "version":1,
                "methods":["shutdown","workspace/completeHeading","workspace/completeLink","workspace/followLink","workspace/graph","workspace/pick","workspace/refresh","workspace/watch"],
                "capabilities":{"graph_labels":true,"graph_center":true}
            }
        })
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
fn picker_reuses_search_labels_and_link_evidence() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    assert!(backend.reply()["result"]["methods"]
        .as_array()
        .unwrap()
        .contains(&json!("workspace/pick")));
    fs::write(
        backend.root.join("a.md"),
        "---\ntitle: Wind\nyear: 2020\n\"\": 2\n\" \": 1\ntags: [systems/io]\n---\nneedle\n[b](b.md)",
    )
    .unwrap();
    fs::write(
        backend.root.join("b.md"),
        "---\nyear: 2024\n\"\": 1\n\" \": 2\ntags: [systems, systems/io]\n---\n[a](a.md)",
    )
    .unwrap();
    let call = |backend: &mut Backend, id, params| backend.call(id, "workspace/pick", params);
    assert_eq!(
        call(&mut backend, 2, json!({"kind":"documents","query":"wind"}))["result"]["items"],
        json!([{"path":"a.md","title":"Wind"}])
    );
    assert_eq!(
        call(&mut backend, 3, json!({"kind":"grep","query":"needle"}))["result"]["items"],
        json!([{"path":"a.md","line":8,"text":"needle"}])
    );
    assert_eq!(
        call(&mut backend, 4, json!({"kind":"labels"}))["result"]["items"],
        json!([{"tag":"systems"},{"tag":"systems/io"}])
    );
    assert_eq!(
        call(&mut backend, 5, json!({"kind":"documents","tag":"systems"}))["result"]["items"],
        json!([{"path":"b.md","title":"b"}])
    );
    assert_eq!(
        call(&mut backend, 6, json!({"kind":"backlinks","source":"a.md"}))["result"]["items"],
        json!([{"path":"b.md"}])
    );
    assert_eq!(
        call(&mut backend, 7, json!({"kind":"related","source":"a.md"}))["result"]["items"],
        json!([{"path":"b.md","score":5,"shared_tags":["systems/io"],"incoming":true,"outgoing":true}])
    );
    assert_eq!(
        call(&mut backend, 8, json!({"kind":"grep","query":""}))["error"]["code"],
        -32602
    );
    assert_eq!(
        call(
            &mut backend,
            9,
            json!({"kind":"backlinks","source":"missing.md"})
        )["error"]["code"],
        -32006
    );
    for n in 0..130 {
        fs::write(backend.root.join(format!("extra{n:03}.md")), "").unwrap();
    }
    let result = call(&mut backend, 10, json!({"kind":"documents"}));
    assert_eq!(result["result"]["items"].as_array().unwrap().len(), 128);
    assert_eq!(result["result"]["truncated"], true);
    fs::write(backend.root.join("large.md"), "broad\n".repeat(100_001)).unwrap();
    let result = call(&mut backend, 11, json!({"kind":"grep","query":"broad"}));
    assert_eq!(result["result"]["items"].as_array().unwrap().len(), 128);
    assert_eq!(result["result"]["truncated"], true);
    let result = call(
        &mut backend,
        12,
        json!({
            "kind":"documents", "tag":"systems/io",
            "sort":{"key":"year","descending":true}
        }),
    );
    assert_eq!(
        result["result"]["items"],
        json!([
            {"path":"b.md","title":"b"},{"path":"a.md","title":"Wind"}
        ])
    );
    for (id, key, first) in [(13, "", "b.md"), (14, " ", "a.md")] {
        let response = call(
            &mut backend,
            id,
            json!({"kind":"documents","sort":{"key":key}}),
        );
        assert_eq!(response["result"]["items"][0]["path"], first);
    }
}

#[test]
fn complete_heading_reads_fresh_resolvable_ids() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    assert!(backend.reply()["result"]["methods"]
        .as_array()
        .unwrap()
        .contains(&json!("workspace/completeHeading")));
    fs::write(backend.root.join("source.md"), "# Source").unwrap();
    let target = backend.root.join("target.md");
    fs::write(&target, "# 風\n\n# 風\n").unwrap();
    let call = |backend: &mut Backend, id, target, query, wiki| {
        backend.call(
            id,
            "workspace/completeHeading",
            json!({"source":"source.md","target":target,"query":query,"wiki":wiki}),
        )
    };
    assert_eq!(
        call(&mut backend, 2, "target#bad", "", true)["error"]["code"],
        -32602
    );
    assert_eq!(
        call(&mut backend, 3, "missing.md", "", false)["error"]["code"],
        -32006
    );
    assert_eq!(
        call(&mut backend, 4, "target", "風-1", true)["result"],
        json!({"items":[{"path":"target.md","title":"風-1","destination":"%E9%A2%A8-1"}]})
    );
    fs::write(target, "# Replaced").unwrap();
    assert_eq!(
        call(&mut backend, 5, "target.md", "風", false)["result"],
        json!({"items":[]})
    );
}

#[test]
fn complete_link_uses_current_notes_and_returns_escaped_destinations() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    assert!(backend.reply()["result"]["methods"]
        .as_array()
        .unwrap()
        .contains(&json!("workspace/completeLink")));
    fs::write(backend.root.join("source.md"), "# Source").unwrap();
    fs::write(
        backend.root.join("target # %.md"),
        "---\ntitle: Needle\n---\n",
    )
    .unwrap();
    let call = |backend: &mut Backend, id, source, query| {
        backend.call(
            id,
            "workspace/completeLink",
            json!({"source":source,"query":query}),
        )
    };
    assert_eq!(call(&mut backend, 2, "", "")["error"]["code"], -32602);
    assert_eq!(
        call(&mut backend, 3, "missing.md", "")["error"]["code"],
        -32006
    );
    assert_eq!(
        call(&mut backend, 4, "source.md", "needle")["result"],
        json!({"items":[{
            "path":"target # %.md",
            "title":"Needle",
            "destination":"./target%20%23%20%25.md"
        }]})
    );
    fs::remove_file(backend.root.join("target # %.md")).unwrap();
    assert_eq!(
        call(&mut backend, 5, "source.md", "needle")["result"],
        json!({"items":[]})
    );
}

#[test]
fn follow_link_reads_fresh_text_and_bounds_its_reply() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    let methods = backend.reply()["result"]["methods"].clone();
    assert!(methods
        .as_array()
        .unwrap()
        .contains(&json!("workspace/followLink")));
    let source = "風 [note](target%20note.md#here)\r\n";
    let target = "# Title\n\n# Here\n";
    let source_file = backend.root.join("source.md");
    let target_file = backend.root.join("target note.md");
    fs::write(&source_file, source).unwrap();
    fs::write(&target_file, target).unwrap();
    let call = |backend: &mut Backend, id, line, column| {
        backend.call(
            id,
            "workspace/followLink",
            json!({"source":"source.md","line":line,"column":column}),
        )
    };
    assert_eq!(call(&mut backend, 2, 0, 4)["error"]["code"], -32602);
    assert_eq!(call(&mut backend, 3, 1, -1)["error"]["code"], -32602);
    assert_eq!(call(&mut backend, 4, 1, 0)["result"], Value::Null);
    assert_eq!(
        call(&mut backend, 5, 1, 4)["result"],
        json!({"path":"target note.md","heading_line":3,"source_text":source,"target_text":target})
    );
    fs::write(&target_file, "# Missing").unwrap();
    assert_eq!(
        call(&mut backend, 6, 1, 4)["result"],
        json!({"problem":"missing_heading"})
    );
    fs::write(&target_file, format!("{target}{}", "a".repeat(1_048_576))).unwrap();
    assert_eq!(call(&mut backend, 7, 1, 4)["error"]["code"], -32005);
    assert_eq!(call(&mut backend, 8, 1, 0)["result"], Value::Null);
}

#[test]
fn graph_requires_a_committed_snapshot_and_empty_params() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    assert_eq!(backend.reply()["result"]["version"], 1);
    assert_eq!(
        backend.call(2, "workspace/graph", json!({"tags":["example"]}))["error"]["code"],
        -32602
    );
    assert_eq!(
        backend.call(3, "workspace/graph", json!({}))["error"]["code"],
        -32002
    );
    assert_eq!(
        backend.call(4, "workspace/refresh", json!({}))["result"],
        json!({"documents":0})
    );
    assert_eq!(
        backend.call(5, "workspace/graph", json!({}))["result"],
        json!({"nodes":[],"edges":[]})
    );
}

#[test]
fn graph_uses_refresh_then_the_latest_committed_watcher_snapshot() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    assert_eq!(backend.reply()["result"]["version"], 1);

    let folder = backend.root.join("notes");
    fs::create_dir(&folder).unwrap();
    let source = backend.root.join("z.md");
    let target = folder.join("風.md");
    let original = "[target](notes/風.md)\n[duplicate](notes/風.md#target)\n[missing](missing.md)";
    fs::write(&source, original).unwrap();
    fs::write(&target, "# Target").unwrap();
    fs::write(
        backend.root.join("a.md"),
        "[target](notes/風.md)\n[z](z.md)",
    )
    .unwrap();
    fs::write(backend.root.join("isolated.md"), "# Isolated").unwrap();

    assert_eq!(
        backend.call(2, "workspace/refresh", json!({}))["result"]["documents"],
        4
    );
    // Changes on disk aren't visible before a refresh or watcher publication.
    fs::write(&target, "# Target\n[back](../z.md)").unwrap();
    assert_eq!(
        backend.call(3, "workspace/graph", json!({}))["result"],
        json!({
            "nodes":["a.md","isolated.md","notes/風.md","z.md"],
            "edges":[
                {"from":"a.md","to":"notes/風.md"},
                {"from":"a.md","to":"z.md"},
                {"from":"z.md","to":"notes/風.md"}
            ]
        })
    );

    assert_eq!(
        backend.call(4, "workspace/watch", json!({}))["result"]["revision"],
        1
    );
    assert_eq!(
        backend.call(5, "workspace/graph", json!({}))["result"]["edges"][2],
        json!({"from":"notes/風.md","to":"z.md"})
    );

    fs::remove_file(&target).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    for id in 6.. {
        let reply = backend.call(id, "workspace/graph", json!({}));
        assert!(reply.get("error").is_none(), "{reply}");
        if reply["result"]["nodes"] == json!(["a.md", "isolated.md", "z.md"]) {
            assert_eq!(
                reply["result"]["edges"],
                json!([{"from":"a.md","to":"z.md"}])
            );
            break;
        }
        assert!(Instant::now() < deadline, "{reply}");
        std::thread::sleep(Duration::from_millis(40));
    }
    assert_eq!(fs::read_to_string(source).unwrap(), original);
}

#[test]
fn graph_response_over_the_frame_limit_is_a_structured_error() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    assert_eq!(backend.reply()["result"]["version"], 1);

    // Distinct links between every pair produce over 1 MiB with modest files.
    let paths: Vec<_> = (0..96)
        .map(|number| format!("{:060}-{number}.md", 0))
        .collect();
    for from in &paths {
        let mut links = String::new();
        for to in paths.iter().filter(|to| *to != from) {
            writeln!(links, "[note]({to})").unwrap();
        }
        fs::write(backend.root.join(from), links).unwrap();
    }
    assert_eq!(
        backend.call(2, "workspace/refresh", json!({}))["result"]["documents"],
        paths.len()
    );
    assert_eq!(
        backend.call(3, "workspace/graph", json!({}))["error"],
        json!({"code":-32005,"message":"response exceeds byte limit"})
    );
    assert_eq!(
        backend.call(4, "shutdown", json!({})),
        json!({"jsonrpc":"2.0","id":4,"result":null})
    );
}

#[test]
fn graph_labels_count_toward_the_frame_limit() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    assert_eq!(backend.reply()["result"]["version"], 1);

    // Each note stays within the frontmatter limit, but the combined labels
    // add over 1 MiB to a graph with no edges.
    let source = format!("---\ntags: [{}]\n---\n", "x".repeat(60 * 1024));
    for number in 0..18 {
        fs::write(backend.root.join(format!("{number}.md")), &source).unwrap();
    }
    assert_eq!(
        backend.call(2, "workspace/refresh", json!({}))["result"]["documents"],
        18
    );
    assert_eq!(
        backend.call(3, "workspace/graph", json!({"include_labels":true}))["error"],
        json!({"code":-32005,"message":"response exceeds byte limit"})
    );
    let plain = backend.call(4, "workspace/graph", json!({"include_labels":false}));
    assert_eq!(plain["result"]["nodes"].as_array().unwrap().len(), 18);
    assert!(plain["result"].get("labels").is_none());
}

#[test]
fn graph_filters_retain_only_edges_between_matching_notes() {
    let mut backend = Backend::start();
    for (path, source) in [
        (
            "a.md",
            "---\ntags: [paper, systems]\n---\n[b](b.md) [c](c.md)",
        ),
        (
            "b.md",
            "---\ntags: [paper, systems, archived]\n---\n[a](a.md)",
        ),
        ("c.md", "---\ntags: [paper, architecture]\n---\n[a](a.md)"),
        ("d.md", "---\ntags: [paper, systems]\n---\n# Isolated"),
    ] {
        fs::write(backend.root.join(path), source).unwrap();
    }
    backend.send(backend.init(&[1]));
    assert_eq!(backend.reply()["result"]["version"], 1);
    assert_eq!(
        backend.call(2, "workspace/refresh", json!({}))["result"]["documents"],
        4
    );
    assert_eq!(
        backend.call(
            3,
            "workspace/graph",
            json!({"all":["paper"],"any":["systems","architecture"],"exclude":["archived"]})
        )["result"],
        json!({"nodes":["a.md","c.md","d.md"],"edges":[{"from":"a.md","to":"c.md"},{"from":"c.md","to":"a.md"}]})
    );
    assert_eq!(
        backend.call(4, "workspace/graph", json!({"all":["missing"]}))["result"],
        json!({"nodes":[],"edges":[]})
    );
    assert_eq!(
        backend.call(5, "workspace/graph", json!({"any":[" x "]}))["error"]["code"],
        -32602
    );
    assert_eq!(
        backend.call(6, "workspace/graph", json!({}))["result"]["nodes"],
        json!(["a.md", "b.md", "c.md", "d.md"])
    );
}

#[test]
fn graph_labels_are_opt_in_and_use_the_lowest_exact_tag_of_retained_nodes() {
    let mut backend = Backend::start();
    fs::create_dir(backend.root.join("notes")).unwrap();
    for (path, source) in [
        ("notes/a b.md", "---\ntags: [paper, alpha, Z, 風]\n---\n"),
        ("order.md", "---\ntags: [Z, 風, alpha, paper]\n---\n"),
        ("skipped.md", "---\ntags: [paper, archived]\n---\n"),
        ("unlabeled.md", "# Untagged"),
    ] {
        fs::write(backend.root.join(path), source).unwrap();
    }
    backend.send(backend.init(&[1]));
    assert_eq!(backend.reply()["result"]["version"], 1);
    assert_eq!(
        backend.call(2, "workspace/refresh", json!({}))["result"]["documents"],
        4
    );

    let plain = json!({
        "nodes":["notes/a b.md","order.md","skipped.md","unlabeled.md"],
        "edges":[]
    });
    assert_eq!(
        backend.call(3, "workspace/graph", json!({}))["result"],
        plain
    );
    assert_eq!(
        backend.call(4, "workspace/graph", json!({"include_labels":false}))["result"],
        plain
    );
    assert_eq!(
        backend.call(5, "workspace/graph", json!({"include_labels":true}))["result"],
        json!({
            "nodes":plain["nodes"],
            "edges":[],
            "labels":{"notes/a b.md":"Z","order.md":"Z","skipped.md":"archived"}
        })
    );
    assert_eq!(
        backend.call(
            6,
            "workspace/graph",
            json!({"all":["paper"],"any":["alpha","風"],"exclude":["archived"],"include_labels":true})
        )["result"],
        json!({
            "nodes":["notes/a b.md","order.md"],
            "edges":[],
            "labels":{"notes/a b.md":"Z","order.md":"Z"}
        })
    );
    assert_eq!(
        backend.call(
            7,
            "workspace/graph",
            json!({"all":["missing"],"include_labels":true})
        )["result"],
        json!({"nodes":[],"edges":[],"labels":{}})
    );
}

#[test]
fn graph_labels_reject_non_boolean_parameters() {
    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    assert_eq!(backend.reply()["result"]["version"], 1);

    for (id, value) in (2..).zip([Value::Null, json!("true"), json!(1), json!([]), json!({})]) {
        assert_eq!(
            backend.call(id, "workspace/graph", json!({"include_labels":value}))["error"],
            json!({"code":-32602,"message":"include_labels must be a boolean"})
        );
    }
}

#[test]
fn graph_can_center_on_an_exact_indexed_note() {
    let mut backend = Backend::start();
    for (name, source) in [
        ("a space.md", "---\ntags: [paper]\n---\n[b](b.md)"),
        ("b.md", "[c](c.md)"),
        ("c.md", "[a](<a space.md>) [far](far.md)"),
        ("far.md", "# Far"),
    ] {
        fs::write(backend.root.join(name), source).unwrap();
    }
    backend.send(backend.init(&[1]));
    assert_eq!(
        backend.reply()["result"]["capabilities"]["graph_center"],
        true
    );
    assert_eq!(
        backend.call(2, "workspace/refresh", json!({}))["result"]["documents"],
        4
    );
    assert_eq!(
        backend.call(
            3,
            "workspace/graph",
            json!({"center":"a space.md","include_labels":true})
        )["result"],
        json!({
            "nodes":["a space.md","b.md","c.md"],
            "edges":[{"from":"a space.md","to":"b.md"},{"from":"b.md","to":"c.md"},{"from":"c.md","to":"a space.md"}],
            "labels":{"a space.md":"paper"}
        })
    );
    for (id, center) in [(4, "a space.md"), (5, "missing.md")] {
        assert_eq!(
            backend.call(
                id,
                "workspace/graph",
                json!({"center":center,"exclude":["paper"]})
            )["error"]["code"],
            -32006
        );
    }
    assert_eq!(
        backend.call(6, "workspace/graph", json!({"center":null}))["error"]["code"],
        -32602
    );
    assert_eq!(
        backend.call(7, "workspace/graph", json!({}))["result"]["nodes"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn live_snapshot_reconciles_changes_and_keeps_the_last_good_revision() {
    let mut backend = Backend::start();
    let root = backend.root.join("notes");
    fs::create_dir(&root).unwrap();
    backend.send(Backend::request(
        1,
        "initialize",
        json!({"versions":[1],"root":root}),
    ));
    assert_eq!(backend.reply()["result"]["version"], 1);
    let mut id = 1;
    let mut request = |backend: &mut Backend, method, params| {
        id += 1;
        backend.send(Backend::request(id, method, params));
        let reply = backend.reply();
        assert_eq!(reply["id"], id);
        reply
    };
    let mut query = |backend: &mut Backend, method| request(backend, method, json!({}));
    let mut watch = |backend: &mut Backend, predicate: &dyn Fn(&Value) -> bool| {
        let expires = Instant::now() + Duration::from_secs(5);
        loop {
            let reply = query(backend, "workspace/watch");
            assert!(reply.get("error").is_none(), "{reply}");
            let status = &reply["result"];
            if predicate(status) {
                break status.clone();
            }
            assert!(Instant::now() < expires, "unexpected status: {status}");
            std::thread::sleep(Duration::from_millis(40));
        }
    };

    let initial = watch(&mut backend, &|_| true);
    assert_eq!(initial, json!({"documents":0,"revision":1,"stale":false}));
    let note = root.join("one.md");
    fs::write(&note, "---\ntitle: Created\n---\n").unwrap();
    let created = watch(&mut backend, &|status| status["documents"] == 1);
    fs::write(&note, "---\ntitle: Edited\n---\n").unwrap();
    let edited = watch(&mut backend, &|status| {
        status["revision"] != created["revision"]
    });
    assert_eq!(edited["documents"], 1);

    let temporary = root.join("atomic-save.tmp");
    fs::write(&temporary, "---\ntitle: Replaced\n---\n").unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(watch(&mut backend, &|_| true), edited);
    fs::rename(temporary, &note).unwrap();
    let replaced = watch(&mut backend, &|status| {
        status["revision"] != edited["revision"]
    });
    assert_eq!(replaced["documents"], 1);
    let renamed_note = root.join("renamed.md");
    fs::rename(note, &renamed_note).unwrap();
    let renamed = watch(&mut backend, &|status| {
        status["revision"] != replaced["revision"]
    });
    assert_eq!(renamed["documents"], 1);

    let moved_root = backend.root.join("moved");
    fs::rename(&root, &moved_root).unwrap();
    let stale = watch(&mut backend, &|status| status["stale"] == true);
    fs::rename(moved_root, &root).unwrap();
    assert_eq!(stale["revision"], renamed["revision"]);
    assert_eq!(stale["documents"], 1);
    let recovered = watch(&mut backend, &|status| status["stale"] == false);
    assert_eq!(recovered, renamed);

    fs::remove_file(renamed_note).unwrap();
    let deleted = watch(&mut backend, &|status| status["documents"] == 0);
    assert!(deleted["revision"].as_u64() > renamed["revision"].as_u64());
    fs::write(root.join("refresh.md"), "# Explicit refresh").unwrap();
    assert_eq!(
        query(&mut backend, "workspace/refresh")["result"],
        json!({"documents":1})
    );
    assert_eq!(
        query(&mut backend, "workspace/watch")["result"]["documents"],
        1
    );
    assert_eq!(
        request(
            &mut backend,
            "workspace/watch",
            json!({"paths":["one.md","renamed.md","refresh.md","REFRESH.md","refresh.md"]})
        )["result"]["contains"],
        json!([false, false, true, false, true])
    );
    assert_eq!(
        request(
            &mut backend,
            "workspace/watch",
            json!({"paths":vec!["one.md";17]})
        )["error"]["code"],
        -32602
    );
    assert!(request(&mut backend, "shutdown", json!({}))["result"].is_null());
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

#[cfg(unix)]
#[test]
fn unreadable_note_does_not_block_live_reconciliation() {
    use std::os::unix::fs::PermissionsExt;

    let mut backend = Backend::start();
    backend.send(backend.init(&[1]));
    assert_eq!(backend.reply()["result"]["version"], 1);
    backend.send(Backend::request(2, "workspace/watch", json!({})));
    assert_eq!(backend.reply()["result"]["revision"], 1);
    let unreadable = backend.root.join("unreadable.md");
    fs::write(&unreadable, "# Locked").unwrap();
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();
    // Privileged runners can read mode-000 files.
    if fs::read(&unreadable).is_ok() {
        return;
    }
    fs::write(backend.root.join("new.md"), "# New").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    for id in 3.. {
        backend.send(Backend::request(
            id,
            "workspace/watch",
            json!({"paths":["new.md","unreadable.md"]}),
        ));
        let reply = backend.reply();
        if reply["result"]["revision"] == 2 && reply["result"]["contains"] == json!([true, true]) {
            assert_eq!(reply["result"]["stale"], false);
            backend.send(Backend::request(id + 1, "workspace/refresh", json!({})));
            assert_eq!(backend.reply()["error"]["code"], -32003);
            backend.send(Backend::request(id + 2, "workspace/watch", json!({})));
            assert_eq!(backend.reply()["result"]["documents"], 2);
            break;
        }
        assert!(Instant::now() < deadline, "{reply}");
        std::thread::sleep(Duration::from_millis(30));
    }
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
