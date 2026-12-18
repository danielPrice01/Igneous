use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use igneous_core::{graph::Graph, index::Index, labels::Filter, workspace::Workspace};
use serde_json::{json, Value};

// The verifier provisions the private backend executable alongside the CLI.
#[test]
#[ignore = "requires the private backend built by scripts/verify.py parity"]
fn same_workspace_agrees_across_core_cli_and_backend() {
    let backend = std::env::var_os("IGNEOUS_TEST_BACKEND")
        .expect("use scripts/verify.py parity to provision the private backend");
    let fixture = Fixture::new();
    let root = fixture.0.join("notes");
    fs::create_dir(&root).unwrap();
    let note = root.join("風 note.md");
    fs::write(
        &note,
        "---\r\ntitle: First\r\ntags: [systems/io]\r\n---\r\n[related](bad.md)\r\n",
    )
    .unwrap();
    let malformed = "---\nrepeat: 1\nrepeat: 2\n---\n";
    fs::write(root.join("bad.md"), malformed).unwrap();
    #[cfg(unix)]
    {
        let outside = fixture.0.join("outside.md");
        fs::write(&outside, "# Must not be indexed").unwrap();
        std::os::unix::fs::symlink(outside, root.join("escape.md")).unwrap();
    }

    check(&root, Path::new(&backend), 2, "First", "systems/io");
    let replacement = "---\ntitle: Replaced\ntags: [systems/io/async]\n---\n[new link](new.md)\n";
    fs::write(root.join("atomic.tmp"), replacement).unwrap();
    fs::rename(root.join("atomic.tmp"), &note).unwrap();
    fs::write(
        root.join("new.md"),
        "---\ntags: [systems/io2]\n---\n# Third\n",
    )
    .unwrap();
    check(
        &root,
        Path::new(&backend),
        3,
        "Replaced",
        "systems/io/async",
    );
    assert_eq!(fs::read_to_string(note).unwrap(), replacement);
    assert_eq!(fs::read_to_string(root.join("bad.md")).unwrap(), malformed);
}

fn check(root: &Path, backend: &Path, count: usize, title: &str, tag: &str) {
    let workspace = Workspace::resolve(root, Some(root), None).unwrap();
    let core = Index::build(&workspace, &[]).unwrap();
    let documents: Vec<_> = core.documents(Filter::default()).collect();
    assert_eq!(documents.len(), count);
    let note = documents
        .iter()
        .find(|document| document.path == "風 note.md")
        .unwrap();
    assert_eq!(note.title, title);
    assert_eq!(note.tags, [tag]);
    assert_eq!(core.diagnostics()[0].code, "duplicate_key");
    assert!(documents
        .iter()
        .all(|document| document.path != "escape.md"));

    let output = Command::new(env!("CARGO_BIN_EXE_igneous"))
        .current_dir(root)
        .env_remove("IGNEOUS_CONFIG")
        .args(["--json", "list"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let listed: Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected: Vec<_> = documents
        .iter()
        .map(|document| json!({"path":document.path, "title":document.title, "tags":document.tags}))
        .collect();
    assert_eq!(listed["data"]["documents"], json!(expected));
    let tags = Command::new(env!("CARGO_BIN_EXE_igneous"))
        .current_dir(root)
        .env_remove("IGNEOUS_CONFIG")
        .args(["--json", "tags"])
        .output()
        .unwrap();
    assert!(tags.status.success(), "{tags:?}");
    let tags: Value = serde_json::from_slice(&tags.stdout).unwrap();
    let (ordered_labels, exact_parent, exclude_parent): (&[&str], &[&str], &[&str]) =
        if tag == "systems/io" {
            (&["systems/io"], &["風 note.md"], &["bad.md"])
        } else {
            (
                &["systems/io/async", "systems/io2"],
                &[],
                &["bad.md", "new.md", "風 note.md"],
            )
        };
    assert_eq!(tags["data"]["tags"], json!(ordered_labels));
    let validated = Command::new(env!("CARGO_BIN_EXE_igneous"))
        .current_dir(root)
        .env_remove("IGNEOUS_CONFIG")
        .args(["--json", "validate"])
        .output()
        .unwrap();
    assert_eq!(validated.status.code(), Some(4));
    let validation: Value = serde_json::from_slice(&validated.stdout).unwrap();
    let diagnostic = &validation["error"]["details"]["diagnostics"][0];
    assert_eq!(diagnostic["path"], core.diagnostics()[0].path);
    assert_eq!(diagnostic["code"], core.diagnostics()[0].code);

    let mut child = Command::new(backend)
        .env_remove("IGNEOUS_CONFIG")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let init =
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"versions":[1],"root":root}});
    let refresh = json!({"jsonrpc":"2.0","id":2,"method":"workspace/refresh","params":{}});
    let mut stdin = child.stdin.take().unwrap();
    writeln!(stdin, "{init}\n{refresh}").unwrap();
    // Keep input open until refresh is complete: EOF cancels pending operations.
    use std::io::{BufRead, BufReader};
    let mut stdout = BufReader::new(child.stdout.take().unwrap());
    let mut reply = String::new();
    stdout.read_line(&mut reply).unwrap();
    let initialized: Value = serde_json::from_str(&reply).unwrap();
    reply.clear();
    stdout.read_line(&mut reply).unwrap();
    let refreshed: Value = serde_json::from_str(&reply).unwrap();
    assert_eq!(initialized["result"]["version"], 1);
    assert_eq!(
        refreshed,
        json!({"jsonrpc":"2.0","id":2,"result":{"documents":count}})
    );
    for (id, flags, params, filter, expected_nodes) in [
        (3, &[][..], json!({}), Filter::default(), None),
        (
            4,
            &["--tag-all", tag][..],
            json!({"all":[tag]}),
            Filter {
                all: &[tag],
                ..Filter::default()
            },
            Some(&["風 note.md"][..]),
        ),
        (
            5,
            &["--tag-any", "systems", "--tag-any", "systems/io"][..],
            json!({"any":["systems","systems/io"]}),
            Filter {
                any: &["systems", "systems/io"],
                ..Filter::default()
            },
            Some(exact_parent),
        ),
        (
            6,
            &["--exclude-tag", "systems/io"][..],
            json!({"exclude":["systems/io"]}),
            Filter {
                exclude: &["systems/io"],
                ..Filter::default()
            },
            Some(exclude_parent),
        ),
    ] {
        let core_graph = Graph::filtered(&core, filter);
        let nodes: Vec<_> = core_graph
            .nodes
            .iter()
            .map(|node| node.path.as_str())
            .collect();
        if let Some(expected_nodes) = expected_nodes {
            assert_eq!(nodes, expected_nodes);
        }
        let edges: Vec<_> = core_graph
            .edges
            .iter()
            .map(|edge| json!({"from":edge.from,"to":edge.to}))
            .collect();
        let expected = json!({"nodes":nodes,"edges":edges});
        let output = Command::new(env!("CARGO_BIN_EXE_igneous"))
            .current_dir(root)
            .env_remove("IGNEOUS_CONFIG")
            .args(["--json", "graph"])
            .args(flags)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        let cli_graph: Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(cli_graph["data"], expected);

        let request = json!({"jsonrpc":"2.0","id":id,"method":"workspace/graph","params":params});
        writeln!(stdin, "{request}").unwrap();
        reply.clear();
        stdout.read_line(&mut reply).unwrap();
        let backend_graph: Value = serde_json::from_str(&reply).unwrap();
        assert_eq!(
            backend_graph,
            json!({"jsonrpc":"2.0","id":id,"result":expected})
        );
    }
    drop(stdin);
    assert!(child.wait().unwrap().success());
}

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("igneous parity {}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
